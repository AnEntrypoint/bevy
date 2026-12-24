import { mixed } from "../world/value.mjs";
import { clamp01, lerp, smoothstep } from "./math.mjs";

export { clamp01, lerp, smoothstep };
const EPS = 1e-9;
const NOTES = { c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 };
const SCALES = {
  major: [0, 2, 4, 5, 7, 9, 11], minor: [0, 2, 3, 5, 7, 8, 10], dorian: [0, 2, 3, 5, 7, 9, 10], phrygian: [0, 1, 3, 5, 7, 8, 10], lydian: [0, 2, 4, 6, 7, 9, 11],
  mixolydian: [0, 2, 4, 5, 7, 9, 10], locrian: [0, 1, 3, 5, 6, 8, 10], harmonicminor: [0, 2, 3, 5, 7, 8, 11], melodicminor: [0, 2, 3, 5, 7, 9, 11],
  pentatonic: [0, 2, 4, 7, 9], majorpentatonic: [0, 2, 4, 7, 9], minorpentatonic: [0, 3, 5, 7, 10], blues: [0, 3, 5, 6, 7, 10], chromatic: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], wholetone: [0, 2, 4, 6, 8, 10],
};
const CHORDS = {
  "": [0, 4, 7], maj: [0, 4, 7], M: [0, 4, 7], m: [0, 3, 7], min: [0, 3, 7], "-": [0, 3, 7], dim: [0, 3, 6], o: [0, 3, 6], aug: [0, 4, 8], "+": [0, 4, 8], sus2: [0, 2, 7], sus4: [0, 5, 7], sus: [0, 5, 7], 5: [0, 7],
  6: [0, 4, 7, 9], m6: [0, 3, 7, 9], 7: [0, 4, 7, 10], maj7: [0, 4, 7, 11], M7: [0, 4, 7, 11], m7: [0, 3, 7, 10], min7: [0, 3, 7, 10], dim7: [0, 3, 6, 9], m7b5: [0, 3, 6, 10], mMaj7: [0, 3, 7, 11],
  9: [0, 4, 7, 10, 14], maj9: [0, 4, 7, 11, 14], m9: [0, 3, 7, 10, 14], add9: [0, 4, 7, 14], 11: [0, 4, 7, 10, 14, 17], 13: [0, 4, 7, 10, 14, 21],
};
const NUMERALS = { i: 0, ii: 1, iii: 2, iv: 3, v: 4, vi: 5, vii: 6 };

export function midiOf(name) {
  if (typeof name === "number") return name;
  const m = /^([a-gA-G])([#bs]*)(-?\d+)?$/.exec(name);
  if (!m) return /^-?[\d.]+$/.test(name) ? +name : null;
  let n = NOTES[m[1].toLowerCase()];
  for (const c of m[2]) n += c === "b" ? -1 : 1;
  return n + ((m[3] === undefined ? 3 : +m[3]) + 1) * 12;
}

const whole = (at, end, value) => ({ at, end, value });

export class Pattern {
  constructor(query) { this.query = query; }

  events(from, to) {
    return this.query(from, to).filter((e) => e.at >= from - EPS && e.at < to - EPS).sort((a, b) => a.at - b.at).map((e) => ({ at: e.at, length: e.end - e.at, value: e.value }));
  }

  map(fn) { return new Pattern((from, to) => this.query(from, to).map((e) => whole(e.at, e.end, fn(e.value, e.at)))); }
  keep(test) { return new Pattern((from, to) => this.query(from, to).filter((e) => test(e.value, e.at))); }

  withPattern(other, join) {
    const steps = reify(other);
    return new Pattern((from, to) => {
      const out = [];
      for (const e of this.query(from, to)) {
        const cycle = Math.floor(e.at + EPS), now = steps.query(cycle, cycle + 1).filter((s) => s.at <= e.at + EPS && s.end > e.at + EPS);
        for (const s of now) out.push(whole(e.at, e.end, join(e.value, s.value)));
      }
      return out;
    });
  }

  set(name, v) {
    if (typeof v === "number" || typeof v === "boolean") return this.map((e) => ({ ...e, [name]: v }));
    return this.withPattern(v, (e, s) => ({ ...e, [name]: typeof s === "object" ? s[name] ?? s.v : /^-?[\d.]+$/.test(s) ? +s : s }));
  }

  fast(n) { return new Pattern((from, to) => this.query(from * n, to * n).map((e) => whole(e.at / n, e.end / n, e.value))); }
  slow(n) { return this.fast(1 / n); }
  every(n, fn) { const other = fn(this); return new Pattern((from, to) => cycles(from, to, (c, a, b) => ((((c % n) + n) % n) === 0 ? other : this).query(a, b))); }
  rate(r) { return this.set("rate", r); }
  prob(p) { return this.keep((v, at) => mixed(Math.round(at * 960), 11, 7) / 4294967296 < p); }
  swing(amount) { return this.shift((at) => { const k = Math.round((at - Math.floor(at)) * 8); return Math.abs((at - Math.floor(at)) * 8 - k) < 1e-6 && k % 2 === 1 ? amount / 16 : 0; }); }
  humanize(amount) { return this.shift((at) => (mixed(Math.round(at * 960), 3, 5) / 4294967296) * amount / 32).map((v, at) => ({ ...v, gain: (v.gain ?? 1) * (1 - amount * 0.3 * (mixed(Math.round(at * 960), 9, 2) / 4294967296)) })); }
  shift(by) { return new Pattern((from, to) => this.query(from - 0.25, to).map((e) => { const d = by(e.at); return whole(e.at + d, e.end + d, e.value); })); }
  scale(factor) { return this.map((v) => ({ ...v, gain: (v.gain ?? 1) * factor })); }
  when(cond) { return cond ? this : silence(); }
  s(bank) { return this.set("s", typeof bank === "string" && !/[\s<>[\]*~]/.test(bank) ? new Pattern((from, to) => cycles(from, to, (c) => [whole(c, c + 1, bank)])) : bank); }
  note(n) { return this.set("note", n).map((v) => ({ ...v, note: midiOf(v.note) })); }
}
for (const name of ["gain", "pan", "lpf", "hpf", "room", "reverbBus", "delaytime", "delayfeedback", "delayxfeed", "delaylpf", "drive", "crush", "grain", "attack", "decay", "sustain", "release", "channel"]) {
  Pattern.prototype[name] = function (v) { return typeof v === "string" && (name === "reverbBus" || name === "channel") ? this.map((e) => ({ ...e, [name]: v })) : this.set(name, v); };
}

function cycles(from, to, fn) {
  const out = [];
  for (let c = Math.floor(from + EPS); c < to - EPS; c++) for (const e of fn(c, Math.max(from, c), Math.min(to, c + 1))) out.push(e);
  return out;
}

const steps = (list) => new Pattern((from, to) => cycles(from, to, (c) => {
  const total = list.reduce((sum, s) => sum + s.weight, 0), out = [];
  let at = 0;
  for (const s of list) {
    const w = s.weight / total;
    for (const e of s.pattern.query(c, c + 1)) out.push(whole(c + at + (e.at - c) * w, c + at + (e.end - c) * w, e.value));
    at += w;
  }
  return out;
}).filter((e) => e.at < to && e.end > from));

const pure = (value) => new Pattern((from, to) => cycles(from, to, (c) => [whole(c, c + 1, value)]));
export const silence = () => new Pattern(() => []);
export const stack = (...patterns) => new Pattern((from, to) => patterns.flatMap((p) => reify(p).query(from, to)));
export const seq = (...patterns) => steps(patterns.map((p) => ({ pattern: reify(p), weight: 1 })));
const turns = (patterns) => new Pattern((from, to) => cycles(from, to, (c, a, b) => {
  const n = patterns.length, i = ((c % n) + n) % n, own = Math.floor(c / n);
  return patterns[i].query(own + (a - c), own + (b - c)).map((e) => whole(e.at - own + c, e.end - own + c, e.value));
}));

export function arrange(...parts) {
  const total = parts.reduce((sum, [n]) => sum + n, 0);
  return new Pattern((from, to) => cycles(from, to, (c, a, b) => {
    let at = ((c % total) + total) % total;
    for (const [n, p] of parts) { if (at < n) return reify(p).query(a, b); at -= n; }
    return [];
  }));
}

function readMini(text) {
  const tokens = text.match(/[~[\]<>(),*/!?@]|[^\s~[\]<>(),*/!?@]+/g) ?? [];
  let i = 0;
  const layers = (end) => {
    const all = [[]];
    while (i < tokens.length && tokens[i] !== end) {
      if (tokens[i] === ",") { all.push([]); i++; continue; }
      const one = step();
      if (Array.isArray(one)) all[all.length - 1].push(...one); else all[all.length - 1].push(one);
    }
    if (end) { if (tokens[i] !== end) throw new Error(`mini: ${end} is missing in "${text}"`); i++; }
    return all;
  };
  const step = () => {
    const t = tokens[i++];
    let pattern, weight = 1, times = 1;
    if (t === "~" || t === "-") pattern = silence();
    else if (t === "[") { const all = layers("]"); pattern = all.length === 1 ? steps(all[0]) : stack(...all.map(steps)); }
    else if (t === "<") pattern = turns(layers(">").flat().map((s) => s.pattern));
    else if (/^[\])>*/!?@(]$/.test(t)) throw new Error(`mini: did not expect ${t} in "${text}"`);
    else pattern = pure(t);
    while (i < tokens.length && /^[*/!?@(]$/.test(tokens[i])) {
      const op = tokens[i++];
      if (op === "*") pattern = pattern.fast(+tokens[i++]);
      else if (op === "/") pattern = pattern.slow(+tokens[i++]);
      else if (op === "@") weight = +tokens[i++];
      else if (op === "!") times = /^\d+$/.test(tokens[i] ?? "") ? +tokens[i++] : times + 1;
      else if (op === "?") pattern = pattern.prob(/^[\d.]+$/.test(tokens[i] ?? "") ? 1 - tokens[i++] : 0.5);
      else {
        const [k, , n] = [+tokens[i], i++, 0], nums = [k];
        while (tokens[i] === ",") { i++; nums.push(+tokens[i++]); }
        if (tokens[i++] !== ")") throw new Error(`mini: ) is missing in "${text}"`);
        const on = pattern, [hits, wide, turn = 0] = nums;
        pattern = steps(Array.from({ length: wide || n }, (_, j) => ({ pattern: ((((j + turn) % wide) * hits) % wide) < hits ? on : silence(), weight: 1 })));
      }
    }
    return times === 1 ? { pattern, weight } : Array.from({ length: times }, () => ({ pattern, weight }));
  };
  const all = layers(null);
  return all.length === 1 ? steps(all[0]) : stack(...all.map(steps));
}

export function reify(v) {
  if (v instanceof Pattern) return v;
  if (typeof v === "string") return readMini(v);
  if (Array.isArray(v)) return steps(v.map((one) => ({ pattern: Array.isArray(one) ? stack(...one.map(reify)) : reify(one), weight: 1 })));
  if (v === null || v === undefined) return silence();
  return pure(v);
}

export const mini = (strings, ...values) => reify(typeof strings === "string" ? strings : String.raw({ raw: strings }, ...values));
export const note = (p) => reify(p).map((v) => (v !== null && typeof v === "object" ? v : { note: midiOf(v) })).keep((v) => v.note !== null);
export const s = (p) => reify(p).map((v) => (typeof v === "string" ? { s: v.split(":")[0], ...(v.includes(":") ? { n: +v.split(":")[1] } : {}) } : v));

const keyOf = (key) => {
  const m = /^([a-gA-G][#b]?)(-?\d+)?[\s:_-]*(.*)$/.exec(key);
  if (!m) throw new Error(`no key ${key}`);
  const name = m[3].replace(/[\s_-]/g, "").toLowerCase() || "major", notes = SCALES[name];
  if (!notes) throw new Error(`no scale ${m[3]}`);
  return { root: midiOf(`${m[1]}${m[2] ?? 3}`), notes };
};
const degree = ({ root, notes }, d) => root + notes[((d % notes.length) + notes.length) % notes.length] + 12 * Math.floor(d / notes.length);

export function scale(key, degrees) {
  const k = keyOf(key);
  if (Array.isArray(degrees)) return degrees.map((d) => (Array.isArray(d) ? d.map((x) => degree(k, x)) : d === null ? null : degree(k, d)));
  if (typeof degrees === "number") return degree(k, degrees);
  return reify(degrees).map((d) => ({ note: degree(k, Math.round(+d)) }));
}

export function chord(name, octave = 3) {
  const m = /^([A-Ga-g][#b]?)(.*)$/.exec(name), notes = m && CHORDS[m[2]];
  if (!notes) throw new Error(`no chord ${name}`);
  const root = midiOf(`${m[1]}${octave}`);
  return notes.map((n) => root + n);
}

export function progression(romans, key) {
  const k = keyOf(key);
  return (typeof romans === "string" ? romans.trim().split(/[\s,-]+/) : romans).map((roman) => {
    const m = /^([b#]?)([ivIV]+)(.*)$/.exec(roman), d = m && NUMERALS[m[2].toLowerCase()];
    if (d === undefined || d === null) throw new Error(`no numeral ${roman}`);
    const shift = m[1] === "b" ? -1 : m[1] === "#" ? 1 : 0;
    if (!m[3]) return [0, 2, 4].map((n) => degree(k, d + n) + shift);
    const kind = m[2] === m[2].toLowerCase() && CHORDS[`m${m[3]}`] ? `m${m[3]}` : m[3], notes = CHORDS[kind] ?? (kind === "°" ? CHORDS.dim : null);
    if (!notes) throw new Error(`no chord ${roman}`);
    return notes.map((n) => degree(k, d) + shift + n);
  });
}

export function arp(chords, mode = "up") {
  const list = Array.isArray(chords[0]) ? chords : [chords];
  return steps(list.map((c) => {
    const up = [...c], down = [...c].reverse();
    const order = mode === "up" ? up : mode === "down" ? down : mode === "updown" ? [...up, ...down.slice(1, -1)] : mode === "random" ? up.map((_, i) => up[mixed(i, up.length, 77) % up.length]) : null;
    if (!order) throw new Error(`no arp ${mode}`);
    return { pattern: note(order), weight: 1 };
  }));
}

export const above = (threshold, x, fade = 0.05) => smoothstep(threshold - fade, threshold + fade, x);
export const below = (threshold, x, fade = 0.05) => 1 - above(threshold, x, fade);
export const between = (lo, hi, x, fade = 0.05) => above(lo, x, fade) * below(hi, x, fade);
export const mapRange = (x, inMin, inMax, outMin, outMax) => outMin + (outMax - outMin) * clamp01((x - inMin) / (inMax - inMin || 1));

let listening = null;
export function on(name, fire, payload) {
  if (listening === null) throw new Error("on() belongs inside pattern(ctx)");
  listening.push({ name, fire: fire instanceof Pattern ? fire : typeof fire === "string" ? reify(fire) : fire, payload });
}

export function compile(module, params, { bpm = 120, now = 0, random = () => 0.5 } = {}) {
  const tempo = { cps: bpm / 240, swing: 0 }, before = listening, triggers = [];
  listening = triggers;
  try {
    const ctx = { params, now: () => now, random, setBpm: (n) => { tempo.cps = n / 240; }, setCps: (n) => { tempo.cps = n; }, setSwing: (a) => { tempo.swing = a; } };
    const made = module.pattern(ctx);
    const pattern = made === null || made === undefined ? silence() : reify(made);
    const swung = tempo.swing ? pattern.swing(tempo.swing) : pattern;
    return { cps: tempo.cps, bpm: tempo.cps * 240, triggers, events: (from, to) => swung.events(from, to) };
  } finally {
    listening = before;
  }
}
