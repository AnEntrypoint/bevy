import * as EASE from "../builtin/easing.mjs";
import { lerp, readOklch } from "../builtin/math.mjs";

const NAMES = { ease: "easeInOutQuad", easeIn: "easeInQuad", easeOut: "easeOutQuad", easeInOut: "easeInOutQuad", "ease-in": "easeInQuad", "ease-out": "easeOutQuad", "ease-in-out": "easeInOutQuad" };

export function easingOf(name) {
  if (name === undefined || name === null) return EASE.linear;
  const fn = EASE[NAMES[name] ?? name];
  if (!fn) throw new Error(`no easing called ${name}`);
  return fn;
}

function moved(from, value) {
  if (typeof value !== "string") return value;
  const m = /^([+-])=\s*(-?[\d.]+)$/.exec(value);
  if (m) return (typeof from === "number" ? from : 0) + (m[1] === "-" ? -m[2] : +m[2]);
  if (readOklch(value)) return value;
  if (/^-?[\d.]+$/.test(value)) return +value;
  throw new Error(`animate cannot move to ${value}`);
}

const picture = (from, value) => { if (typeof value !== "string") throw new Error("animate vector moves to the text of a picture"); return value; };

export function trackOf(path, value, was, duration, easing) {
  const isPicture = path === "vector", step = isPicture ? picture : moved, now = isPicture ? was?.svg ?? (typeof was === "string" ? was : undefined) : was, stops = [], ease = easingOf(easing);
  if (Array.isArray(value)) {
    if (value.length === 0) throw new Error(`animate ${path}: an empty list`);
    if (value[0] !== null && typeof value[0] === "object") {
      let at = 0, from = now;
      for (const one of value) {
        const span = one.duration ?? duration / value.length, to = step(from, one.value);
        stops.push({ at, span, from: from ?? to, to, ease: one.easing ? easingOf(one.easing) : ease });
        at += span;
        from = to;
      }
      return { path, stops, length: at };
    }
    let from = step(now, value[0]);
    if (value.length === 1) return { path, stops: [{ at: 0, span: duration, from: now ?? from, to: from, ease }], length: duration };
    const span = duration / (value.length - 1);
    for (let i = 1; i < value.length; i++) { const to = step(from, value[i]); stops.push({ at: (i - 1) * span, span, from, to, ease }); from = to; }
    return { path, stops, length: duration };
  }
  const to = step(now, value);
  return { path, stops: [{ at: 0, span: duration, from: now ?? to, to, ease }], length: duration };
}

export function valueOf(track, t) {
  const { stops } = track;
  let i = stops.length - 1;
  while (i > 0 && stops[i].at > t) i--;
  const s = stops[i], u = s.span > 0 ? Math.min(1, Math.max(0, (t - s.at) / s.span)) : 1;
  if (track.path === "vector") return u >= 1 || s.from === s.to ? s.to : { svg: s.to, from: s.from, mix: s.ease(u) };
  return u >= 1 ? s.to : lerp(s.from, s.to, s.ease(u));
}

export class Tween {
  constructor(row, keyframes, { duration = 1, easing, delay = 0, direction = "normal", loop = false }, now, read) {
    if (!(duration >= 0)) throw new Error(`animate: duration ${duration}`);
    if (!["normal", "reverse", "alternate"].includes(direction)) throw new Error(`animate: no direction ${direction}`);
    this.row = row;
    this.keyframes = keyframes;
    this.duration = duration;
    this.easing = easing;
    this.direction = direction;
    this.times = loop === true ? Infinity : loop === false ? 1 : Math.max(1, loop);
    this.start = now + delay;
    this.read = read;
    this.tracks = null;
    this.length = 0;
    this.off = false;
    this.paths = new Set(Object.keys(keyframes));
    for (const [path, value] of Object.entries(keyframes)) trackOf(path, value, 0, duration, easing);
  }

  step(now, write) {
    if (now < this.start) return false;
    if (this.tracks === null) {
      this.tracks = Object.entries(this.keyframes).filter(([path]) => this.paths.has(path)).map(([path, value]) => trackOf(path, value, this.read(this.row, path), this.duration, this.easing));
      this.length = Math.max(1e-6, ...this.tracks.map((t) => t.length));
    }
    const run = (now - this.start) / this.length, over = run >= this.times;
    const round = over ? this.times - 1 : Math.floor(run), t = over ? 1 : run - round;
    const back = this.direction === "reverse" || (this.direction === "alternate" && round % 2 === 1);
    for (const track of this.tracks) {
      if (!this.paths.has(track.path)) continue;
      const value = valueOf(track, (back ? 1 - t : t) * this.length), shown = track.path === "vector" ? this.row.data.vector : null;
      if (shown?.svg !== undefined && shown.svg === value.svg && shown.from === value.from) write(this.row, "vector.mix", value.mix); else write(this.row, track.path, value);
    }
    return over;
  }
}
