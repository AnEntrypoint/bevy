import * as THREE from "./three.mjs";
import { desk, tell } from "./desk.mjs";
import { Mesh } from "./meshes.mjs";
import { Things, SHADES } from "./things.mjs";
import { Kind, Look, wired } from "./materials.mjs";
import { Painted } from "./painted.mjs";
import { where } from "./rows.mjs";
import { readColour } from "./colour.mjs";

export const WIDE = 9, HIGH = 18, PACE = 12;
const HALF = 4, FLAME = 9, ROOM = 512, CELL = 9, RISE = 14, CHEER = 5;
const PROFILES = { classic: [[0, 0.12], [0.12, 0.3], [0.3, 0.44], [0.5, 0.4], [0.72, 0.24], [0.88, 0.12], [1, 0]], slender: [[0, 0.1], [0.12, 0.2], [0.3, 0.29], [0.5, 0.27], [0.72, 0.17], [0.88, 0.09], [1, 0]] };
const TOWERS = { classic: [[0, 1, 1]], slender: [[0, 1, 1]], twin: [[-2, 1, 0.72], [2, 0.76, 0.72]] };
const STATES = {
  unlit: { power: 0.16, tall: 1.6, restless: 0.2, quick: 0.3, embers: 0, chance: 0 }, idle: { power: 1, tall: 8, restless: 1, quick: 1, embers: 1, chance: 0.4 }, weaving: { power: 1.9, tall: 9, restless: 1.7, quick: 1.9, embers: 5, chance: 0.95 },
  settling: { power: 0.7, tall: 6.8, restless: 0.7, quick: 0.6, embers: 0, chance: 0 }, guttering: { power: 0.5, tall: 5, restless: 2.4, quick: 2.2, embers: 0, chance: 0 }, sleeping: { power: 0.35, tall: 5, restless: 0.3, quick: 0.35, embers: 0, chance: 0 },
};
const STYLES = { calm: 0.5, crackle: 2.3, pulse: 1, wave: 0.8 }, LOOKS = { auto: 1, curious: 1.35, happy: 0.5, sleepy: 0.35 }, INK = [0.02, 0.012, 0.025];
export const hashOf = (text) => { let h = 2166136261; for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619); return h | 0; };
const chance = (seed, a, b = 0, c = 0) => { let h = seed ^ Math.imul(a + 1, 0x9e3779b1) ^ Math.imul(b + 1, 0x85ebca6b) ^ Math.imul(c + 1, 0xc2b2ae35); h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d); h = Math.imul(h ^ (h >>> 12), 0x297a2d39); return ((h ^ (h >>> 15)) >>> 0) / 4294967296; };
const wideAt = (profile, u) => { for (let k = 1; k < profile.length; k++) if (u <= profile[k][0]) { const [a, from] = profile[k - 1], [b, to] = profile[k]; return from + ((to - from) * (u - a)) / (b - a); } return 0; };
const full = new Uint8Array(WIDE * WIDE * FLAME), isFull = (x, y, z) => Math.abs(x) <= HALF && Math.abs(z) <= HALF && y >= 0 && y < FLAME && full[(y * WIDE + z + HALF) * WIDE + x + HALF] === 1;

let kind = null, cube = null;
function voxelKind() {
  if (kind) return kind;
  const m = new Painted();
  m.unlit = true; m.colorNode = wired("vec3", "things[thing_at].tint.rgb").mul(THREE.TSL.normalWorld.y.mul(0.14).add(0.86));
  return (kind = new Kind("wisp", { material: m, shades: false, where: "a wisp" }));
}
function voxelMesh() {
  if (cube) return cube;
  const made = new THREE.BoxGeometry(1, 1, 1), of = (name) => new Float32Array(made.getAttribute(name).array);
  return (cube = new Mesh({ positions: of("position"), normals: of("normal"), uvs: of("uv"), indices: new Uint32Array(made.index.array) }));
}

const wisps = new Set(), one = new Float64Array(16);
export class Wisp {
  constructor(shown, spec) {
    Object.assign(this, { shown, spec: null, things: new Things(ROOM), look: new Look(voxelKind()), cells: new Float32Array(ROOM * CELL), count: 0, step: -1, cheer: -Infinity, sparks: 0 });
    this.read(spec);
    this.things.block(0, 0, 0); this.things.wear(voxelMesh(), this.look, { place: shown.place });
    wisps.add(this);
  }
  word(table, name, or) { const { spec } = this, said = spec[name] ?? or; if (Object.hasOwn(table, said)) return said; tell(new Error("a wisp's " + name + " is " + Object.keys(table).join(", ") + ", not '" + said + "'"), where(this.shown.row, "wisp." + name)); return or; }
  read(spec) {
    const { row } = this.shown, had = this.spec && this.expression, mode = desk.world.modeOf?.(row.place) ?? "3d";
    this.spec = spec;
    this.state = this.word(STATES, "state", "idle"); this.expression = this.word(LOOKS, "expression", "auto"); this.shape = this.word(TOWERS, "shape", "classic"); this.style = spec.burnStyle === undefined ? null : this.word(STYLES, "burnStyle", "calm");
    this.seed = typeof spec.seed === "number" ? spec.seed | 0 : hashOf(String(row.id)); this.size = spec.size ?? 0.8; this.mouth = Math.max(0, Math.min(1, spec.mouth ?? 0)); this.colour = readColour(spec.color ?? "#ffb35c");
    this.isFlat = mode === "2d-side" || mode === "2d-top"; this.isTop = mode === "2d-top";
    if (had && had !== "happy" && this.expression === "happy") this.cheer = Math.floor(desk.time * PACE);
    this.step = -1;
  }
  put(x, y, z, sx, sy, sz, r, g, b) { if (this.count === ROOM) return; const { cells } = this, at = CELL * this.count++; cells[at] = x; cells[at + 1] = y; cells[at + 2] = z; cells[at + 3] = sx; cells[at + 4] = sy; cells[at + 5] = sz; cells[at + 6] = r; cells[at + 7] = g; cells[at + 8] = b; }
  burn(step) {
    const { seed, shape, style, isFlat, colour } = this, mood = STATES[this.state], time = (step / PACE) * mood.quick, profile = PROFILES[shape] ?? PROFILES.slender, deep = isFlat ? 0 : HALF, scroll = Math.floor(time * 7);
    const sputter = this.state === "guttering" && chance(seed, 77, step >> 1) < 0.35 ? 0.5 : 1, beat = style === "pulse" ? 1 + 0.2 * Math.sin(time * 5) : 1, tall = Math.min(FLAME, mood.tall * sputter * beat * (1 + 0.06 * Math.sin(time * 2.6))), restless = mood.restless * (style ? STYLES[style] : 1), power = mood.power * sputter * beat, lean = (chance(seed, 3) - 0.5) * 1.6;
    this.count = 0; this.sparks = 0;
    full.fill(0);
    for (let y = 0; y < Math.min(FLAME, Math.ceil(tall)); y++) for (const [aside, high, wide] of TOWERS[shape]) {
      const u = (y + 0.5) / (tall * high);
      if (u >= 1) continue;
      const bend = aside + lean * u * u + (style === "wave" ? Math.sin(time * 4 - y * 0.9) * 1.3 * u : Math.sin(time * 1.3) * 0.4 * u), far = wideAt(profile, u) * 10 * wide;
      for (let z = -deep; z <= deep; z++) for (let x = -HALF; x <= HALF; x++) if (Math.hypot(x - bend, z) <= far + (chance(seed, x + HALF + WIDE * (z + HALF), y - scroll, 3) - 0.5) * restless * (0.3 + 1.3 * u)) full[(y * WIDE + z + HALF) * WIDE + x + HALF] = 1;
    }
    let front = isFlat ? 0 : HALF + 1;
    for (let y = 0; y < FLAME; y++) for (let z = -deep; z <= deep; z++) for (let x = -HALF; x <= HALF; x++) {
      if (!isFull(x, y, z)) continue;
      if (!isFlat && y >= 1 && y <= 4 && Math.abs(x) <= 1 && z < front) front = z;
      if (!isFlat && isFull(x - 1, y, z) && isFull(x + 1, y, z) && isFull(x, y - 1, z) && isFull(x, y + 1, z) && isFull(x, y, z - 1) && isFull(x, y, z + 1)) continue;
      const hot = Math.max(0, 1 - y / tall) * (0.8 + 0.4 * chance(seed, x + HALF + WIDE * (z + HALF), y - scroll, 5)), by = power * (0.45 + 1.25 * hot), white = power * 0.32 * hot * hot;
      this.put(x, y, z, 1, 1, 1, colour[0] * by + white, colour[1] * by + white, colour[2] * by + white);
    }
    for (let k = 0; k < mood.embers; k++) { const at = step + k * 5 + 1000 * RISE, turn = Math.floor(at / RISE); if (chance(seed, k, turn, 9) < mood.chance) this.spark(k, turn, at % RISE, Math.max(1, power)); }
    for (let k = 0; k < CHEER; k++) { const age = step - this.cheer - k; if (age >= 0 && age < RISE) this.spark(20 + k, this.cheer, age, 1.6); }
    if (this.state !== "unlit") this.wearFace(step, isFlat ? 0.7 : Math.min(front, 0) - 0.4);
  }
  spark(k, turn, age, power) {
    const { seed, isFlat, colour } = this, share = 1 - age / RISE, big = 0.35 + 0.35 * share, by = power * (0.6 + 1.6 * share), white = 0.3 * share * power;
    this.sparks++;
    this.put(Math.round((chance(seed, k, turn, 1) - 0.5) * 5 + Math.sin(age * 0.6 + k)), FLAME - 1 + (age * (HIGH - FLAME)) / RISE, isFlat ? 0 : Math.round((chance(seed, k, turn, 2) - 0.5) * 5), big, big, big, colour[0] * by + white, colour[1] * by + white, colour[2] * by + white);
  }
  wearFace(step, z) {
    const { state, expression, seed, mouth } = this, isAsleep = state === "sleeping", eyes = 3, isBlinking = expression !== "happy" && chance(seed, 5, step >> 1) < 0.03, open = isAsleep ? 0.12 : isBlinking ? 0.15 : LOOKS[expression];
    this.put(-1.25, eyes, z, 0.75, 1.3 * open, 0.4, ...INK); this.put(1.25, eyes + (expression === "curious" ? 0.35 : 0), z, 0.75, 1.3 * open, 0.4, ...INK);
    this.lips = "shut";
    if (isAsleep) return;
    if (mouth >= 0.6) { this.lips = "tall"; this.put(0, eyes - 1.6, z, 0.9, 1.5, 0.4, ...INK); }
    else if (mouth >= 0.25) { this.lips = "small"; this.put(0, eyes - 1.4, z, 0.7, 0.6, 0.4, ...INK); }
    else if (expression !== "sleepy" && state !== "guttering") { const wide = expression === "happy" ? 1.3 : 0.9; this.lips = "smile"; this.put(0, eyes - 1.55, z, wide, 0.28, 0.4, ...INK); for (const side of [-1, 1]) this.put(side * (wide / 2 + 0.15), eyes - 1.3, z, 0.3, 0.3, 0.4, ...INK); }
  }
  lay() {
    const { things, cells, count, isTop, shown } = this, e = shown.matrix.elements, unit = this.size / HIGH, up = isTop ? 8 : 4, way = isTop ? 4 : 8, turn = isTop ? -unit : unit;
    for (let k = 0; k < count; k++) {
      const at = CELL * k, x = cells[at], y = cells[at + 1] + 0.5, z = cells[at + 2], sx = cells[at + 3] * unit, sy = cells[at + 4] * turn, sz = cells[at + 5] * unit;
      for (let c = 0; c < 3; c++) { one[c] = e[c] * sx; one[4 + c] = e[up + c] * sy; one[8 + c] = e[way + c] * sz; one[12 + c] = e[12 + c] + e[c] * x * unit + e[up + c] * y * turn + e[way + c] * z * unit; }
      things.matrix(k, one); things.tint(k, cells[at + 6], cells[at + 7], cells[at + 8], 1);
    }
    things.block(0, 0, count);
    const mid = (HIGH / 2) * turn;
    things.ball(0, e[12] + e[up] * mid, e[13] + e[up + 1] * mid, e[14] + e[up + 2] * mid, this.size * 0.65 * shown.matrix.getMaxScaleOnAxis());
  }
  live() { const step = Math.floor(desk.time * PACE); if (step === this.step) return; this.step = step; this.burn(step); this.lay(); }
  place() { if (this.step < 0) this.live(); else this.lay(); }
  dress(shown) { shown.dressThings(this.things); this.things.flag(SHADES, false); }
  change() { const spec = this.shown.data.wisp; if (!spec) return false; this.read(spec); if (this.shown.isUp) { this.place(); this.dress(this.shown); } return true; }
  box() { const { size, isTop, isFlat } = this, half = size / 4, thin = size / HIGH / 2; return isTop ? { min: [-half, -thin, -size], max: [half, thin, 0] } : { min: [-half, 0, isFlat ? -thin : -half], max: [half, size, isFlat ? thin : half] }; }
  drop() { wisps.delete(this); this.things.drop(); this.look.drop(); }
}
export function burnWisps() { for (const wisp of wisps) if (wisp.shown.isUp && !wisp.shown.isHidden && !wisp.shown.isUnseen) wisp.live(); }
