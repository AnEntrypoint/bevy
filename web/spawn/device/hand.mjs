import { KEYS, keyIndex, MOUSE0, PAD0, PAD2, PAD_STRIDE, PAD_PARTS } from "./keys.mjs";

const POINTERS = 16, LANDS_MOUSE = 256, LANDS_FINGER = 512, LANDS_PEN = 1024, PICK_WAIT = 0.25, REST = 0.15, WATCHED = 2;
const MOUSE_BITS = [1, 4, 2, 8, 16];
const landingOf = (type) => (type === "mouse" ? LANDS_MOUSE : type === "pen" ? LANDS_PEN : LANDS_FINGER);

export function makeHand(device) {
  const { size, inShell, typing, camera, place, ray, pads, coarse } = device;
  let seconds = 0, freed = false, landing = 0, landedAt = 0, waitMode = 0, usualWait = 0, pressSerial = 0, answered = 0, tap = null, canceled = 0, locked = false;
  let touch = coarse(), touchSaid = false, firstAnswered = 0, target = 0, targetSerial = 0, targetAt = 0;
  const seen = new Array(POINTERS).fill(null), seenThing = new Array(POINTERS).fill(null), seenIndex = new Array(POINTERS).fill(0), watched = new Array(POINTERS).fill(-Infinity), askedFor = new Map();

  const queues = Array.from({ length: POINTERS }, () => []), owners = new Array(POINTERS).fill(null);
  class Pointer {
    constructor(index) { this.index = index; this.x = NaN; this.y = NaN; this.dx = 0; this.dy = 0; this.raw = 0; this.was = 0; this.pointerType = index === 0 && !touch ? "mouse" : "touch"; this.taken = false; }
    get buttons() { return this.index === 0 ? this.raw | landing : this.raw; }
    get down() { return (this.raw & 1) === 1 && !this.taken && !(this.index === 0 && waits()); }
    get pressed() { return this.down && (this.was & 1) === 0; }
    get released() { return (this.raw & 1) === 0 && (this.was & 1) === 1; }
    get at() { watched[this.index] = seconds; return seen[this.index]; }
    get thing() { watched[this.index] = seconds; return seenThing[this.index]; }
    get instanceIndex() { watched[this.index] = seconds; return seenIndex[this.index]; }
  }
  const waits = () => landing !== 0 && waitMode !== 0;
  const pointers = Array.from({ length: POINTERS }, (_, i) => new Pointer(i)), first = pointers[0];

  const EYE = new Float64Array(11), RAY = new Float64Array(11), origin = { space: 0, x: 0, y: 0, z: 0 }, direction = { x: 0, y: 0, z: 0 };
  function rays(out) {
    const c = camera(), { width, height } = size();
    if (c === null || c === undefined || !(first.x === first.x) || width === 0 || height === 0) { out[0] = -1; return out; }
    if (ray && ray(first.x, first.y, out)) return out;
    if (!place(c, EYE)) { out[0] = -1; return out; }
    const nx = (2 * first.x) / width - 1, ny = 1 - (2 * first.y) / height, aspect = width / height, view = c.camera;
    let x = 0, y = 0, z = -1, ox = 0, oy = 0;
    if (view > 0) { const t = Math.tan(view / 2); x = nx * t * aspect; y = ny * t; }
    else { const half = Math.max(c.size?.y ?? 1, (c.size?.x ?? 1) / aspect) / 2; ox = nx * half * aspect; oy = ny * half; }
    const cy = Math.cos(EYE[4]), sy = Math.sin(EYE[4]), cx = Math.cos(EYE[5]), sx = Math.sin(EYE[5]), cz = Math.cos(EYE[6]), sz = Math.sin(EYE[6]);
    const turn = (vx, vy, vz, at) => {
      const ax = vx * cz - vy * sz, ay = vx * sz + vy * cz, by = ay * cx - vz * sx, bz = ay * sx + vz * cx;
      out[at] = ax * cy + bz * sy; out[at + 1] = by; out[at + 2] = bz * cy - ax * sy;
    };
    turn(ox, oy, 0, 1);
    out[1] += EYE[1]; out[2] += EYE[2]; out[3] += EYE[3];
    const long = Math.hypot(x, y, z);
    turn(x / long, y / long, z / long, 4);
    out[0] = EYE[0];
    return out;
  }

  const wheel = { shown: 0, next: 0, last: 0 };
  const pointer = {
    get x() { return first.x; }, get y() { return first.y; }, get dx() { return first.dx; }, get dy() { return first.dy; },
    get wheel() { return wheel.shown; },
    get touch() { return touch; }, set touch(is) { touchSaid = true; touch = !!is; },
    get buttons() { return tap !== null ? tap : first.taken || waits() ? 0 : first.raw; }, set buttons(is) { tap = is & 255; },
    get down() { return (this.buttons & 1) === 1; },
    get pressed() { return tap !== null ? (tap & 1) === 1 : first.pressed; },
    get released() { return first.released; },
    get pointerType() { return first.pointerType; },
    get at() { return first.at; },
    get thing() { return first.thing; },
    get instanceIndex() { return first.instanceIndex; },
    get origin() { rays(RAY); origin.space = Math.max(0, RAY[0]); origin.x = RAY[1]; origin.y = RAY[2]; origin.z = RAY[3]; return origin; },
    get direction() { rays(RAY); direction.x = RAY[4]; direction.y = RAY[5]; direction.z = RAY[6]; return direction; },
    ray: rays,
  };

  const picks = {
    wanted: false, serial: 0, x: 0, y: 0,
    answer(serial, thing, instanceIndex, space, x, y, z) {
      if (serial < answered) return;
      const of = askedFor.get(serial) ?? 0;
      answered = serial;
      if (of === 0) firstAnswered = serial;
      for (const old of askedFor.keys()) if (old < serial) askedFor.delete(old);
      seenThing[of] = thing || null; seenIndex[of] = instanceIndex ?? 0;
      seen[of] = space === undefined || space === null || (space === 0 && !thing) ? null : { space, x, y, z };
    },
  };

  const held = new Uint8Array(KEYS.length), stops = new Uint8Array(KEYS.length), spared = new Array(KEYS.length).fill(""), claimed = new Uint8Array(5);
  let keyQueue = [], keysDown = 0;
  const keys = [...KEYS];
  keys.held = (key) => {
    if (key === undefined) return keysDown > 0;
    const k = typeof key === "string" ? keyIndex(key) : +key;
    if (k >= MOUSE0 && k < PAD0) return (first.raw & MOUSE_BITS[k - MOUSE0]) !== 0;
    return held[k] === 1;
  };
  Object.defineProperty(keys, "held", { enumerable: false });
  const pad = { axes: new Float64Array(17) };

  function release(cancel) {
    for (let k = 1; k < MOUSE0; k++) if (held[k] === 1 || keyQueue.some((q) => q[0] === k)) keyQueue.push([k, 0]);
    for (let p = 0; p < POINTERS; p++) if (owners[p] !== null || pointers[p].raw !== 0) { queues[p].push({ press: true, buttons: 0, cancel, x: NaN, y: NaN, type: null }); owners[p] = null; }
  }

  function stopped(event, k) {
    if (k < 1 || stops[k] === 0) return false;
    const how = stops[k] - 1;
    if (event.metaKey && how !== 3) return false;
    if (event.ctrlKey && how === 0 && !/^Control/.test(event.code)) return false;
    if ((event.ctrlKey || event.metaKey) && spared[k] !== "" && spared[k].includes(String(event.key).toLowerCase())) return false;
    return true;
  }

  const moveQueued = (p, x, y, dx, dy, type) => {
    const queue = queues[p], last = queue[queue.length - 1];
    if (last !== undefined && !last.press) { last.x = x; last.y = y; last.dx += dx; last.dy += dy; return; }
    queue.push({ press: false, x, y, dx, dy, type });
  };
  const ownerOf = (id) => owners.indexOf(id);
  const whereX = new Float64Array(POINTERS), whereY = new Float64Array(POINTERS);

  const hears = {
    pointerdown(event) {
      if (inShell(event)) return;
      if (event.cancelable && event.pointerType === "mouse") event.preventDefault();
      if (event.pointerType === "mouse") return hears.mousebuttons(event);
      if (ownerOf(event.pointerId) >= 0) return;
      const p = owners.indexOf(null);
      if (p < 0) return;
      owners[p] = event.pointerId; whereX[p] = event.clientX; whereY[p] = event.clientY;
      if (!touchSaid) touch = true;
      queues[p].push({ press: true, buttons: 1, x: event.clientX, y: event.clientY, type: event.pointerType });
    },
    mousebuttons(event) {
      if (owners[0] !== null && owners[0] !== "mouse") return;
      owners[0] = event.buttons === 0 ? null : "mouse";
      if (!touchSaid) touch = false;
      queues[0].push({ press: true, buttons: event.buttons & 255, x: event.clientX, y: event.clientY, type: "mouse" });
    },
    pointermove(event) {
      if (event.pointerType === "mouse") {
        if (owners[0] !== null && owners[0] !== "mouse") return;
        if (inShell(event) && owners[0] === null) return;
        moveQueued(0, event.clientX, event.clientY, event.movementX || 0, event.movementY || 0, "mouse");
        const queued = queues[0].findLast((q) => q.press), known = queued === undefined ? first.raw : queued.buttons;
        if ((event.buttons & 255) !== known && (owners[0] === "mouse" || !inShell(event)) && event.button !== -1) hears.mousebuttons(event);
        return;
      }
      const p = ownerOf(event.pointerId);
      if (p < 0) return;
      moveQueued(p, event.clientX, event.clientY, event.clientX - whereX[p], event.clientY - whereY[p], event.pointerType);
      whereX[p] = event.clientX; whereY[p] = event.clientY;
    },
    pointerup(event, cancel = false) {
      if (event.pointerType === "mouse") { if (owners[0] === "mouse") hears.mousebuttons(event); return; }
      const p = ownerOf(event.pointerId);
      if (p < 0) return;
      owners[p] = null;
      queues[p].push({ press: true, buttons: 0, cancel, x: NaN, y: NaN, type: null });
    },
    pointercancel(event) { hears.pointerup(event, true); },
    mousedown(event) {
      if (inShell(event)) return;
      const k = MOUSE0 + event.button;
      if (event.button !== 0 || stops[k] !== 0) event.preventDefault();
    },
    mouseup(event) { if (!inShell(event) && event.button > 2) { const code = event.button === 3 ? "BrowserBack" : "BrowserForward"; if (stops[keyIndex(code)] !== 0 || stops[MOUSE0 + event.button] !== 0) event.preventDefault(); } },
    contextmenu(event) { if (!inShell(event)) event.preventDefault(); },
    wheel(event) {
      if (inShell(event)) return;
      if (event.cancelable) event.preventDefault();
      const unit = event.deltaMode === 1 ? 100 / 3 : event.deltaMode === 2 ? size().height : 1;
      wheel.last = event.deltaY * unit; wheel.next += wheel.last;
    },
    keydown(event) {
      if (inShell(event)) return;
      const k = keyIndex(event.code);
      if (typing()) {
        if (event.isComposing || String(event.key).length === 1 || !/^(Enter|NumpadEnter|Escape|Tab|F\d+)$/.test(event.code || event.key)) return;
        if (event.code === "Tab") event.preventDefault();
      } else if (stopped(event, k)) event.preventDefault();
      const code = k > 0 ? k : keyIndex(event.key);
      if (code < 1 || event.repeat) return;
      keyQueue.push([code, 1]);
    },
    keyup(event) {
      const k = keyIndex(event.code);
      if (/^Meta/.test(event.code)) for (let i = 1; i < MOUSE0; i++) if (held[i] === 1) keyQueue.push([i, 0]);
      const code = k > 0 ? k : keyIndex(event.key);
      if (code > 0) keyQueue.push([code, 0]);
    },
    blur() { release(true); },
    pointerlockchange(is) { locked = is; if (is) { const { width, height } = size(); first.x = width / 2; first.y = height / 2; } },
  };

  const changedKeys = new Uint8Array(KEYS.length);
  function beatKeys() {
    if (keyQueue.length === 0) return;
    const later = [];
    changedKeys.fill(0);
    for (const change of keyQueue) {
      const [k, is] = change;
      if (changedKeys[k] === 1) later.push(change);
      else if (held[k] !== is) { held[k] = is; keysDown += is === 1 ? 1 : -1; changedKeys[k] = 1; }
    }
    keyQueue = later;
  }

  function beatPointer(p) {
    const s = pointers[p], queue = queues[p];
    s.dx = s.dy = 0; s.was = s.raw;
    let changed = false;
    while (queue.length !== 0) {
      const event = queue[0];
      if (!event.press) {
        if (changed && event.type === "mouse") break;
        if (!(locked && p === 0)) { s.x = event.x; s.y = event.y; }
        s.dx += event.dx; s.dy += event.dy;
        if (event.type !== null && s.raw === 0) s.pointerType = event.type;
        queue.shift();
        continue;
      }
      if (changed || (p === 0 && event.buttons === 0 && (freed || waits()))) break;
      queue.shift();
      if (event.buttons === s.raw) continue;
      changed = true;
      if (p > 0 && s.raw === 0) { seen[p] = seenThing[p] = null; seenIndex[p] = 0; }
      const falls = (event.buttons & ~s.raw) !== 0, lands = falls && (s.raw === 0 || (event.buttons & ~s.raw & 1) !== 0);
      s.raw = event.buttons;
      if (event.type !== null) { s.pointerType = event.type; if (!(locked && p === 0)) { s.x = event.x; s.y = event.y; } }
      if (falls) canceled &= ~(1 << p);
      else if (s.raw === 0) { if (event.cancel) canceled |= 1 << p; else canceled &= ~(1 << p); }
      if (lands && p === 0) { landing = landingOf(s.pointerType); landedAt = seconds; waitMode = usualWait; pressSerial = picks.serial + 1; }
    }
  }

  const thrown = (x, y) => Math.hypot(x, y) >= REST;
  function beatPads() {
    const list = pads();
    if (list === null) return;
    pad.axes.fill(0); held.fill(0, PAD0);
    let n = 0;
    for (const one of list) {
      if (!one || !one.connected || n === 4) continue;
      n++;
      const apart = n > 1 && claimed[n] === 1, from = n > 1 ? PAD2 + (n - 2) * PAD_STRIDE : -1;
      let any = 0;
      for (let i = 0; i < PAD_PARTS.length; i++) {
        const button = one.buttons[i];
        if (!button || !(button.pressed || button.value > 0.5)) continue;
        any = 1;
        if (from > 0) held[from + 1 + i] = 1;
        if (!apart) held[PAD0 + i] = 1;
      }
      if (from > 0) held[from] = any;
      for (let stick = 0; stick < 4; stick += 2) {
        const x = one.axes[stick] ?? 0, y = one.axes[stick + 1] ?? 0;
        if (!thrown(x, y)) continue;
        if (n > 1) { pad.axes[4 * n - 3 + stick] = x; pad.axes[4 * n - 2 + stick] = y; }
        if (!apart && Math.hypot(x, y) > Math.hypot(pad.axes[stick], pad.axes[stick + 1])) { pad.axes[stick] = x; pad.axes[stick + 1] = y; }
      }
    }
  }

  function aim(now) {
    const pressing = waits() || (landing !== 0 && usualWait !== 0);
    const wanted = (p) => pointers[p].x === pointers[p].x && ((p === 0 && pressing) || now - watched[p] < WATCHED);
    let next = target;
    if (pressing) next = 0;
    else if (answered >= targetSerial || !wanted(target) || now - targetAt > PICK_WAIT) {
      for (let i = 1; i <= POINTERS; i++) if (wanted((target + i) % POINTERS)) { next = (target + i) % POINTERS; break; }
    }
    picks.wanted = wanted(next);
    if (!picks.wanted) return;
    picks.serial++; picks.x = pointers[next].x; picks.y = pointers[next].y;
    if (next !== target || answered >= targetSerial || now - targetAt > PICK_WAIT) { target = next; targetSerial = picks.serial; targetAt = now; }
    askedFor.set(picks.serial, next);
    if (askedFor.size > 64) askedFor.delete(askedFor.keys().next().value);
  }

  function still(now) {
    seconds = now; tap = null;
    for (const s of pointers) { s.dx = s.dy = 0; s.was = s.raw; }
    wheel.shown = 0;
  }
  function beat(now) {
    seconds = now; tap = null;
    freed = false;
    if (landing !== 0 && (waitMode === 0 || firstAnswered >= pressSerial || now - landedAt > PICK_WAIT)) { freed = waitMode !== 0; landing = 0; }
    for (let p = 0; p < POINTERS; p++) if (queues[p].length !== 0 || pointers[p].dx !== 0 || pointers[p].dy !== 0 || pointers[p].was !== pointers[p].raw) beatPointer(p);
    if (first.x !== first.x && !touch) { const { width, height } = size(); if (width > 0) { first.x = width / 2; first.y = height / 2; } }
    wheel.shown = wheel.next; wheel.next = 0; wheel.last = 0;
    beatKeys(); beatPads();
    aim(now);
  }

  function stopKeys(key, how = 0, except = "") {
    if (key === undefined) { stops.fill(0); spared.fill(""); claimed.fill(0); return; }
    const k = typeof key === "string" ? keyIndex(key) : +key;
    if (!(k > 0 && k < KEYS.length)) throw new Error('page.stops: "' + key + '" is no key');
    stops[k] = how + 1; spared[k] = except;
    if (k >= PAD2) claimed[2 + Math.floor((k - PAD2) / PAD_STRIDE)] = 1;
  }
  function picked(wait, how) {
    if (wait === undefined) return firstAnswered >= pressSerial;
    if (landing !== 0) waitMode = wait;
    if (how === undefined) usualWait = wait;
    return undefined;
  }
  const page = {
    head: null,
    stops: stopKeys,
    carried: (key) => (key === undefined ? 0 : false),
    canceled: () => canceled,
    picked,
    wheel() { const by = wheel.last; wheel.next -= by; wheel.last = 0; return by; },
  };
  return { pointers, pointer, keys, pad, page, picks, hears, beat, still, release, get padded() { return held.subarray(PAD0, PAD2).includes(1); } };
}
