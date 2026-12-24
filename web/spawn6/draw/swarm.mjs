import { desk, tell, dropId } from "./desk.mjs";
import { Buffer, makeProgram, makeGroup, bufferRow, viewRow, counted, compute } from "./gpu.mjs";
import { main } from "./view.mjs";
import { roll, rounded, sheetProgram, Groups, mannersNow, numbersOf, HEADS } from "./fx.mjs";

export const SWARM_CAPS = { low: 20000, medium: 50000, high: 120000, ultra: 120000 }, LARGE = { low: 2000, medium: 4000, high: 4000, ultra: 4000 };
const HEAD = 32, GRAIN_BYTES = 80, SINK = 16, SIDE = 96, NONE = 0xffffffff, TIMES = [0, 0.25, 0.5, 1, 2, 4], NOWHERE = -1e9, BUCKETS = 1024, STANDING = 60, ALIKE = new Set(["dies", "lives"]);

const known = (e) => (typeof e === "number" ? e : e?.k === "num" ? e.v : null);
export function sizesOf(plan, constants, P, E, X) {
  const many = new Map(), was = E[0], R = new Float64Array(6);
  for (const pop of plan.pops) {
    let most = 0;
    if (!pop.data.when) for (const t of TIMES) { E[0] = t; pop.emit(constants, P, E, X, R); const got = pop.data.count ? R[0] : pop.data.rate && pop.life ? R[1] * pop.life[1] : 0; if (got > most) most = got; }
    if (pop.burst) most = Math.max(most, pop.burst.count[1] * (pop.burst.every && pop.life ? Math.ceil(pop.life[1] / Math.max(0.05, pop.burst.every[0])) + 1 : 1));
    if (!pop.data.when && !pop.life && (pop.data.rate || pop.burst?.every)) { E[0] = 1; pop.emit(constants, P, E, X, R); most = Math.max(most, (pop.data.rate ? R[1] : 0) * STANDING, pop.burst?.every ? (pop.burst.count[1] * STANDING) / Math.max(0.05, pop.burst.every[0]) : 0); }
    many.set(pop, Math.min(most, pop.data.max ?? Infinity));
  }
  const named = new Map(plan.pops.map((pop) => [pop.name, pop]));
  for (let turn = 1; turn < plan.pops.length; turn++) for (const pop of plan.pops) {
    const { when } = pop.data, from = named.get(when?.pop);
    if (!from || !pop.life) continue;
    let each = pop.whenCount[1];
    if (when.on === "lives" && when.rate !== null) { E[0] = 1; pop.emit(constants, P, E, X, R); each *= Math.max(0, R[2]) * pop.life[1]; } else if (from.life) each *= Math.max(1, pop.life[1] / Math.max(0.05, from.life[0]));
    many.set(pop, Math.min(many.get(from) * each, pop.data.max ?? Infinity));
  }
  E[0] = was;
  return many;
}
const strideOf = (pop) => pop.wide + (pop.isRead ? pop.outWide : 0);
const canSwarm = (pop) => {
  const { data } = pop, { when } = data;
  if (!data.render.length || !data.render.every((sink) => sink.kind === "sprite" && (!Array.isArray(sink.textures) || sink.textures.length <= 8))) return false;
  if (data.collide || (when && (!ALIKE.has(when.on) || !pop.life))) return false;
  return when?.on !== "lives" || pop.pulls.every((one) => one.kind !== "rand");
};
export function swarmsOf(plan, P, E, X) {
  const flags = plan.pops.map(() => false);
  if ((desk.limits.maxStorageBuffersPerShaderStage ?? 8) < 8) return flags;
  const can = (plan.swarms ??= plan.pops.map(canSwarm));
  if (!can.some(Boolean)) return flags;
  const at = new Map(plan.pops.map((pop, k) => [pop.name, k])), root = plan.pops.map((pop, k) => k), find = (k) => { while (root[k] !== k) k = root[k]; return k; }, many = sizesOf(plan, plan.constants, P, E, X), large = LARGE[desk.quality] ?? 4000;
  plan.pops.forEach((pop, k) => { const from = pop.data.when?.pop; if (from !== undefined) root[find(k)] = find(at.get(from)); });
  const fine = plan.pops.map(() => true), isLarge = plan.pops.map(() => false);
  plan.pops.forEach((pop, k) => { const its = find(k); if (!can[k]) fine[its] = false; if (many.get(pop) >= large) isLarge[its] = true; });
  return plan.pops.map((pop, k) => fine[find(k)] && isLarge[find(k)]);
}

const real = (text) => (/[.e]/i.test(text) ? text : text + ".0"), literal = (v) => (v < 0 ? "(" + real(String(v)) + ")" : real(String(v)));
const WORD = /X\.(?:paths|fields)\[\d+\](?:\.count)?|U\.Q\[\d+\]|D\[o(?:\+(\d+))?\]|V\[q(?:\+(\d+))?\]|E\[(\d+)\]|P\[(\d+)\]|K\[(\d+)\]|U\.roll\(id,(\d+)\)|Math\.(\w+)|X\.floor|U\.(\w+)|const (\w+)=|([A-Za-z_]\w*)|((?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)/g;
export function tablesOf(plan) {
  if (plan.tables) return plan.tables;
  const list = [], paths = [], fields = [], counts = [];
  let at = 0;
  const add = (values) => { const from = at; list.push(values); at += values.length; return from; };
  for (const path of plan.book.paths) { const { count, long, from, sums, points } = path, out = new Float32Array(2 + 8 * count); out[0] = count; out[1] = long; for (let k = 0; k < count; k++) { out[2 + 8 * k] = from[k]; out[3 + 8 * k] = sums[k]; for (let n = 0; n < 6; n++) out[4 + 8 * k + n] = points[6 * k + n]; } counts.push(count); paths.push(add(out)); }
  for (const { half, size, wide, data } of plan.book.fields) { const out = new Float32Array(7 + data.length); out.set(half); out.set(size, 3); out[6] = wide; out.set(data, 7); fields.push(add(out)); }
  const data = new Float32Array(at);
  at = 0;
  for (const values of list) { data.set(values, at); at += values.length; }
  return (plan.tables = { data, paths, fields, counts });
}
export function translated(words, constants, paramsAt, tables = null, tablesAt = 0) {
  return words.replace("const qx=px,qy=py,qz=pz;", "let qx=px;let qy=py;let qz=pz;").replace(WORD, (all, d, v, e, p, k, r, math, tool, name, word, number) => {
    if (all.startsWith("U.Q[")) return "Q[" + all.slice(4, -1) + "u]";
    if (all.startsWith("X.") && all !== "X.floor") { const [, kind_, n, count] = /X\.(paths|fields)\[(\d+)\](\.count)?/.exec(all); return count ? real(String(tables.counts[n])) : tablesAt + tables[kind_][n] + "u"; }
    if (all.startsWith("D[")) return "D[o+" + (d ?? 0) + "u]";
    if (all.startsWith("V[")) return "V[" + (v ?? 0) + "]";
    if (e !== undefined) return all;
    if (p !== undefined) return "bitcast<f32>(env[" + (paramsAt + +p) + "u])";
    if (k !== undefined) return literal(constants[+k]);
    if (r !== undefined) return "roll_(id," + r + "u)";
    if (math !== undefined) return math === "pow" ? "pow_" : math === "cbrt" ? "cbrt_" : math;
    if (all === "X.floor") return "floor_at";
    if (tool !== undefined) return tool + "_";
    if (name !== undefined) return "let " + name + "=";
    if (word !== undefined) return word;
    return real(number);
  });
}

const HELPERS = [
  "fn f_(k: u32) -> f32 { return bitcast<f32>(env[k]); }",
  "fn roll_(id: u32, k: u32) -> f32 { var h = (id ^ ((k + 1u) * 0x9e3779b1u)) * 0x85ebca6bu; h ^= h >> 13u; h *= 0xc2b2ae35u; h ^= h >> 16u; return f32(h >> 8u) / 16777216.0; }",
  "fn sat_(v: f32) -> f32 { return clamp(v, 0.0, 1.0); } fn or_(a: f32, b: f32) -> f32 { return select(a, b, a == 0.0); } fn step_(a: f32, b: f32) -> f32 { return select(0.0, 1.0, a >= b); } fn soft_(v: f32) -> f32 { return v * v * (3.0 - 2.0 * v); }",
  "fn cbrt_(v: f32) -> f32 { return pow(max(v, 0.0), 0.3333333333); } fn pow_(a: f32, b: f32) -> f32 { if (a == 0.0) { return select(0.0, 1.0, b == 0.0); } if (a > 0.0) { return pow(a, b); } let n = round(b); if (abs(b - n) > 1e-5) { return 0.0; } return pow(-a, b) * (1.0 - 2.0 * f32(i32(n) & 1)); }",
  "fn knot_(x: f32, y: f32, z: f32) -> f32 { return roll_((bitcast<u32>(i32(x)) * 73856093u) ^ (bitcast<u32>(i32(y)) * 19349663u) ^ (bitcast<u32>(i32(z)) * 83492791u), 7u) * 2.0 - 1.0; }",
  "fn noise1_(x: f32) -> f32 { let i = floor(x); return mix(knot_(i, 0.0, 0.0), knot_(i + 1.0, 0.0, 0.0), soft_(x - i)); }",
  "fn noise3_(x: f32, y: f32, z: f32) -> f32 { let i = floor(x); let j = floor(y); let k = floor(z); let u = soft_(x - i); let v = soft_(y - j); let w = soft_(z - k); let a = mix(mix(knot_(i, j, k), knot_(i + 1.0, j, k), u), mix(knot_(i, j + 1.0, k), knot_(i + 1.0, j + 1.0, k), u), v); let b = mix(mix(knot_(i, j, k + 1.0), knot_(i + 1.0, j, k + 1.0), u), mix(knot_(i, j + 1.0, k + 1.0), knot_(i + 1.0, j + 1.0, k + 1.0), u), v); return mix(a, b, w); }",
  "var<private> spun_: vec3<f32>;",
  "fn curl_(x: f32, y: f32, z: f32, t: f32) { let p = vec3<f32>(y, z, x); let q = vec3<f32>(z, x, y); let k = vec3<f32>(0.0, 1.0, 2.0); spun_ = sin(p * 1.7 + t * 0.7 + k * 2.1) * cos(q * 1.3 - t * 0.5 + k) + 0.5 * sin(q * 3.1 + p * 0.9 + t * 1.1 + k * 4.3); }",
  "fn curled_(k: f32) -> f32 { return spun_[u32(k)]; }",
  "fn across_(x: f32, y: f32, z: f32, k: f32) -> f32 { var a = select(vec3f(0.0, z, -y), vec3f(-z, 0.0, x), abs(y) < 0.9); a /= or_(length(a), 1.0); let n = u32(k); if (n < 3u) { return a[n]; } let b = cross(vec3f(x, y, z), a); return b[n - 3u]; }",
].join("\n");
const LINES = [
  "var<private> Q: array<f32, 8>;",
  "fn strip_(r: u32, f: f32) { for (var k = 0u; k < 3u; k++) { let a = f_(r + 2u + k); let b = f_(r + 5u + k); Q[k] = a + (b - a) * f; Q[3u + k] = b - a; } }",
  "fn bare_() { for (var k = 0u; k < 8u; k++) { Q[k] = 0.0; } }",
  "fn along_(p: u32, t: f32) { let n = u32(f_(p)); if (n == 0u) { bare_(); return; } let want = clamp(t, 0.0, 1.0) * f_(p + 1u); var low = 0u; var high = n - 1u; while (low < high) { let mid = (low + high) / 2u; if (f_(p + 3u + 8u * mid) < want) { low = mid + 1u; } else { high = mid; } } let r = p + 2u + 8u * low; strip_(r, (want - f_(r)) / max(f_(r + 1u) - f_(r), 1e-9)); }",
  "fn segment_(p: u32, nth: f32) { let n = u32(f_(p)); if (n == 0u) { bare_(); return; } strip_(p + 2u + 8u * (u32(nth) % n), 0.5); }",
].join("\n");
const BLOCKS = "fn fieldAt_(p: u32, x: f32, y: f32, z: f32) { let half_ = vec3f(f_(p), f_(p + 1u), f_(p + 2u)); let size = vec3f(f_(p + 3u), f_(p + 4u), f_(p + 5u)); let wide = u32(f_(p + 6u)); let at = clamp(vec3f(x, y, z) / half_ * 0.5 + 0.5, vec3f(0.0), vec3f(1.0)) * (size - 1.0); let low = floor(at); let f = at - low; for (var c = 0u; c < min(wide, 8u); c++) { var sum = 0.0; for (var n = 0u; n < 8u; n++) { let up = vec3f(f32(n & 1u), f32((n >> 1u) & 1u), f32(n >> 2u)); let i = min(size - 1.0, low + up); let w = mix(1.0 - f, f, up); let spot = u32(i.x + size.x * (i.y + size.y * i.z)); sum += w.x * w.y * w.z * f_(p + 7u + spot * wide + c); } Q[c] = sum; } }";
const FLOORS = [
  "fn cell_(x: i32, z: i32) -> f32 { return heights[u32(((z % 96) + 96) % 96) * 96u + u32(((x % 96) + 96) % 96)]; }",
  "fn floor_at(x: f32, z: f32) -> f32 { let u = x / f_(20u); let v = z / f_(20u); let a = floor(u); let b = floor(v); if (abs(a - f_(21u)) > 46.0 || abs(b - f_(22u)) > 46.0) { return -1e9; } let i = i32(a); let j = i32(b); let p = vec4f(cell_(i, j), cell_(i + 1, j), cell_(i, j + 1), cell_(i + 1, j + 1)); let low = min(min(p.x, p.y), min(p.z, p.w)); if (low < -1e8) { return low; } return mix(mix(p.x, p.y, u - a), mix(p.z, p.w, u - a), v - b); }",
  "fn slope_at(x: f32, z: f32) -> vec3f { let c = f_(20u); let l = floor_at(x - c, z); let r = floor_at(x + c, z); let n = floor_at(x, z - c); let f = floor_at(x, z + c); if (min(min(l, r), min(n, f)) < -1e8) { return vec3f(0.0, 1.0, 0.0); } return normalize(vec3f(l - r, 2.0 * c, n - f)); }",
].join("\n");
const PLACES = "fn grid_() -> mat4x3f { return mat4x3f(vec3f(f_(MATu), f_(MATu + 1u), f_(MATu + 2u)), vec3f(f_(MATu + 3u), f_(MATu + 4u), f_(MATu + 5u)), vec3f(f_(MATu + 6u), f_(MATu + 7u), f_(MATu + 8u)), vec3f(f_(MATu + 9u), f_(MATu + 10u), f_(MATu + 11u))); }";
const ALIGNED = { full: "", camera: "", yaw: "", velocity: "let way = vec3f(D[o + 3u], D[o + 4u], D[o + 5u]); let pace = length(way); if (pace > 1e-4) { axis = way * (f_(SAT + 2u) + 1e-5 / pace); }", axis: "axis = vec3f(f_(SAT + 4u), f_(SAT + 5u), f_(SAT + 6u)) * (f_(SAT + 2u) + 1e-5);", ground: "axis = vec3f(D[o + 8u], D[o + 9u], D[o + 10u]);" };

export function layoutOf(plan) { const eAt = HEAD, pAt = eAt + plan.book.wide, mAt = pAt + Math.max(1, plan.book.paramWide); return { eAt, pAt, mAt, sAt: mAt + 12 }; }
export function simWords(pop, plan, { hasHeirs = false, isHost = false } = {}, from = null) {
  const { eAt, pAt, mAt, sAt } = layoutOf(plan), { words, data, rides } = pop, S = strideOf(pop), tAt = sAt + SINK * data.render.length, tables = tablesOf(plan), cut = (text, [head, tail]) => translated(text.slice(head.length, text.length - tail.length), plan.constants, pAt, tables, tAt), { floor } = data, isKin = data.when?.on === "lives", all = words.birth + words.tick + words.draw, isGrounded = Boolean(floor) || /X\.floor/.test(all);
  const binds = ["0 4 write", "1 4 write", "2 4 write", "3 4 read"], out = [];
  out.push("struct Grain { place: vec4f, tint: vec4f, axis: vec4f, more: vec4f, lay: vec4f }", "@group(1) @binding(0) var<storage, read_write> D: array<f32>;", "@group(1) @binding(1) var<storage, read_write> ids: array<u32>;", "@group(1) @binding(2) var<storage, read_write> grains: array<Grain>;", "@group(1) @binding(3) var<storage, read> env: array<u32>;");
  if (isGrounded) { binds.push("4 4 read"); out.push("@group(1) @binding(4) var<storage, read> heights: array<f32>;"); }
  if (hasHeirs) { binds.push("5 4 write"); out.push("@group(1) @binding(5) var<storage, read_write> own: array<atomic<u32>>;"); }
  if (from) { binds.push("6 4 read"); out.push("@group(1) @binding(6) var<storage, read> gone: array<" + (isKin ? "f32" : "u32") + ">;"); }
  out.push("var<private> E: array<f32, " + plan.book.wide + ">; var<private> V: array<f32, " + pop.outWide + ">;", HELPERS);
  if (isGrounded) out.push(FLOORS);
  if (/X\.(paths|fields)/.test(all)) out.push(LINES);
  if (/X\.fields/.test(all)) out.push(BLOCKS);
  if (rides || from?.rides) out.push(PLACES.replaceAll("MATu", mAt + "u"));
  out.push("fn birth(o: u32, id: u32, bx: f32, by: f32, bz: f32, ex: f32, ey: f32, ez: f32, nth: f32) { var px = bx; var py = by; var pz = bz; var vx = ex; var vy = ey; var vz = ez; let nx = D[o + 8u]; let ny = D[o + 9u]; let nz = D[o + 10u]; let age = 0.0;" + cut(words.birth, HEADS.birth) + "}");
  out.push("fn tick(o: u32, id: u32, dt: f32) { let age = D[o + 6u] + dt; let life = D[o + 7u]; let nx = D[o + 8u]; let ny = D[o + 9u]; let nz = D[o + 10u]; var px = D[o]; var py = D[o + 1u]; var pz = D[o + 2u]; var vx = D[o + 3u]; var vy = D[o + 4u]; var vz = D[o + 5u]; D[o + 6u] = age;" + cut(words.tick, HEADS.tick) + "}");
  out.push("fn show(o: u32, id: u32) { let age = D[o + 6u]; let life = D[o + 7u]; let px = D[o]; let py = D[o + 1u]; let pz = D[o + 2u]; let vx = D[o + 3u]; let vy = D[o + 4u]; let vz = D[o + 5u]; let nx = D[o + 8u]; let ny = D[o + 9u]; let nz = D[o + 10u];" + cut(words.draw, HEADS.draw) + "}");
  out.push("fn leave(o: u32, id: u32) {" + (hasHeirs ? " let rows = (arrayLength(&own) - 4u) / " + (S + 1) + "u; let w = 4u + (atomicAdd(&own[0], 1u) % rows) * " + (S + 1) + "u; atomicStore(&own[w], id); for (var k = 0u; k < " + S + "u; k++) { atomicStore(&own[w + 1u + k], bitcast<u32>(D[o + k])); } " : "") + "}");
  out.push("fn named(serial: u32) -> u32 { let id = ((env[9] ^ ((env[3] + serial) * 0x9e3779b1u)) * 0x5bd1e995u) ^ " + (pop.salt * 7919) + "u; return select(id, 1u, id == 0u); }", "fn clean(o: u32) { let turn = D[o + 11u]; for (var k = 0u; k < " + S + "u; k++) { D[o + k] = 0.0; } D[o + 9u] = 1.0; D[o + 11u] = (turn + 1.0) % 65536.0; }");
  const anchor = rides ? "0.0, 0.0, 0.0, 0.0, 0.0, 0.0" : "E[2], E[3], E[4], E[5] * f_(10u), E[6] * f_(10u), E[7] * f_(10u)";
  let born, follow = "";
  if (from) {
    const KS = strideOf(from), wide = KS + 1, { when } = data, [low, high] = pop.whenCount, salt = pop.salt * 104729;
    const turned = !from.rides === !rides ? "return v;" : from.rides ? "return grid_() * vec4f(v, point);" : "let m = grid_(); let far = v - m[3] * point; return vec3f(dot(far, m[0]), dot(far, m[1]), dot(far, m[2]));";
    const pulls = pop.pulls.map(({ kind, at, to, wide: n, turns }) => {
      if (kind === "rand") return "D[o + " + to + "u] = roll_(gone[w], 9999u);";
      if (turns) return "{ let v = turned_(w, " + at + "u, " + (turns === 1 ? "1.0" : "0.0") + "); D[o + " + to + "u] = v.x; D[o + " + (to + 1) + "u] = v.y; D[o + " + (to + 2) + "u] = v.z; }";
      return Array.from({ length: kind === "local" ? 3 : n }, (_, k) => "D[o + " + (to + k) + "u] = src_(w + " + ((kind === "V" ? from.wide : 0) + at + k) + "u)" + (kind === "local" && !from.rides ? " - E[" + (2 + k) + "]" : "") + ";").join(" ");
    }).join(" ");
    const luck = "if (" + (when.probability < 1 ? "roll_(luck, 71u) >= " + literal(when.probability) : "false") + ") { return 0u; } if (part >= u32(floor(" + literal(low) + " + " + literal(high + 1 - low) + " * roll_(luck, 72u) * 0.999999))) { return 0u; }";
    const made = "let id = named(i); clean(o); for (var k = 8u; k < 11u; k++) { D[o + k] = src_(w + k); } " + pulls + " let there = turned_(w, 0u, 1.0); birth(o, id, " + (data.on ? anchor : "there.x, there.y, there.z, 0.0, 0.0, 0.0") + ", f32(nth)); return id; }";
    out.push("fn src_(k: u32) -> f32 { return " + (isKin ? "gone[k]" : "bitcast<f32>(gone[k + 1u])") + "; }", "fn turned_(w: u32, at: u32, point: f32) -> vec3f { let v = vec3f(src_(w + at), src_(w + at + 1u), src_(w + at + 2u)); " + turned + " }");
    if (isKin) {
      out.push("fn heir(i: u32, o: u32, span: f32) -> u32 { let per = env[19]; let p = i / per; let w = p * " + KS + "u; if (w + " + KS + "u > arrayLength(&gone) || !(src_(w + 7u) > 0.0)) { return 0u; } let nth = i % per; let turn = u32(src_(w + 11u)); if (nth / (env[25] * " + high + "u) != turn % env[24]) { return 0u; } let part = nth % " + high + "u; let age = src_(w + 6u);",
        when.rate === null ? "if (age > span + 1e-5) { return 0u; }" : "if (env[8] != 1u) { return 0u; } let slots = i32(env[25]); let now = i32(floor(age * f_(23u))); let was = i32(floor(max(0.0, age - span) * f_(23u))); let back = ((now - i32((nth / " + high + "u) % env[25])) % slots + slots) % slots; if (now - back <= max(was, 0)) { return 0u; }",
        "let luck = ((p * 0x9e3779b1u) ^ (turn * 0x85ebca6bu)) ^ " + salt + "u; " + luck, made);
      born = "if (s == 1u) { let next = heir(i, o, h * f32(steps)); if (next != 0u) { id = next; } }";
      if (pulls) { out.push("fn follow(i: u32, o: u32, span: f32) { let w = (i / env[19]) * " + KS + "u; if (w + " + KS + "u <= arrayLength(&gone) && src_(w + 7u) > 0.0 && src_(w + 6u) + span + 0.05 >= D[o + 6u]) { " + pulls + " } }"); follow = " follow(i, o, h * f32(steps));"; }
    } else {
      out.push("fn heir(i: u32, o: u32, room: u32) -> u32 { let rows = (arrayLength(&gone) - 4u) / " + wide + "u; let each = " + high + "u; let total = gone[0] * each; if (total == 0u) { return 0u; } let first = max(gone[1], gone[0] - min(gone[0], rows)) * each; let last = total - 1u; let back = (last % room + room - i) % room; if (back > last) { return 0u; } let nth = last - back; if (nth < first) { return 0u; }",
        "let w = 4u + ((nth / each) % rows) * " + wide + "u; let part = nth % each; let luck = gone[w] ^ " + salt + "u; " + luck, made);
      born = "if (s == 1u && open) { let next = heir(i, o, room); if (next != 0u) { id = next; } }";
    }
  } else if (data.count) born = "if (id != 0u && i >= env[5]) { leave(o, id); id = 0u; } if (id == 0u && open && i < env[5]) { id = named(i + room * s); clean(o); birth(o, id, " + anchor + ", f32(i)); }";
  else born = "let nth = (i + room - env[6]) % room; if (nth < env[7] && (nth * steps) / env[7] + 1u == s) { let there = mix(start, stop, (f32(nth) + 0.5) / f32(env[7])); E[2] = there.x; E[3] = there.y; E[4] = there.z; id = named(i + room * s); clean(o); birth(o, id, " + anchor + ", f32(env[15] + nth)); E[2] = at.x; E[3] = at.y; E[4] = at.z; }";
  let settle = "if (D[o + 6u] >= D[o + 7u] || env[8] == 2u) { leave(o, id); id = 0u; continue; }";
  if (pop.wrap) settle += pop.wrap.map((half, k) => (half > 0 ? " { let from_ = D[o + " + k + "u]" + (rides ? "" : " - E[" + (2 + k) + "]") + "; let half_ = " + literal(half) + "; if (abs(from_) > half_) { D[o + " + k + "u] = " + (rides ? "" : "E[" + (2 + k) + "] + ") + "from_ - 2.0 * half_ * floor((from_ + half_) / (2.0 * half_)); } }" : "")).join("");
  if (floor) {
    const back = rides ? "let m = grid_(); let away = vec3f(x, ground, z) - m[3]; let spot = vec3f(dot(away, m[0]), dot(away, m[1]), dot(away, m[2]));" : "let spot = vec3f(x, ground, z);", add = (k) => (rides ? " + E[" + (2 + k) + "]" : "");
    const met = { die: "leave(o, id); id = 0u; continue;", stick: "D[o + 3u] = 0.0; D[o + 4u] = 0.0; D[o + 5u] = 0.0;", bounce: "let v = vec3f(D[o + 3u], D[o + 4u], D[o + 5u]); let into = dot(v, n); if (into < 0.0) { let share = " + (data.bounce ? "f_(11u)" : "0.5") + "; let next = (v - n * into) * (0.5 + 0.5 * share) - n * into * share; D[o + 3u] = next.x; D[o + 4u] = select(next.y, max(0.0, next.y), -into * share < 0.15); D[o + 5u] = next.z; }" }[floor];
    if (!met) throw new Error("pop " + pop.name + ": floor and collide are die, stick or bounce");
    settle += " { let x = D[o]" + add(0) + "; let z = D[o + 2u]" + add(2) + "; let ground = floor_at(x, z); if (D[o + 1u]" + add(1) + " <= ground) { let n = slope_at(x, z); " + back + " D[o] = spot.x; D[o + 1u] = spot.y + 0.004; D[o + 2u] = spot.z; D[o + 8u] = n.x; D[o + 9u] = n.y; D[o + 10u] = n.z; " + met + " } }";
  }
  const sinks = data.render.map((sink, n) => {
    const at = sAt + n * SINK, isPiece = sink.align === "segment", seg = pop.cols.get("seg")?.at, align = isPiece ? (seg === undefined ? null : "axis = vec3f(D[o + " + seg + "u], D[o + " + (seg + 1) + "u], D[o + " + (seg + 2) + "u]);") : ALIGNED[sink.align ?? "full"], glow = pop.extras.get(n + " glow")?.at;
    if (align === null) throw new Error("align segment needs a path() to be born on");
    if (align === undefined) throw new Error("a particle aligns full, yaw, velocity, axis, segment or ground, not '" + sink.align + "'");
    return "{ let g = " + n + "u * room + i; if (id == 0u || " + (isPiece ? "" : "!(V[3] > 0.0) || ") + "!(V[7] > 0.002)) { grains[g].place.w = 0.0; } else { var p = vec3f(V[0], V[1], V[2]); var axis = vec3f(0.0); " + align.replaceAll("SAT + ", at + "u + ") + (rides ? " let m = grid_(); p = m * vec4f(p, 1.0); axis = m[0] * axis.x + m[1] * axis.y + m[2] * axis.z;" : "") +
      " let layer = min(env[" + (at + 1) + "u] - 1u, u32(roll_(id, 9997u) * f32(env[" + (at + 1) + "u]))); grains[g] = Grain(vec4f(p, " + (isPiece ? "max(V[3], 1e-5)" : "V[3]") + "), vec4f(V[4], V[5], V[6], V[7]), vec4f(axis, V[8]), vec4f(V[9], f_(" + at + "u), V[11], f_(" + (at + 8) + "u + layer)), vec4f(V[12], V[13], V[10], " + (glow === undefined ? "0.0" : "max(0.0, V[" + glow + "])") + ")); } }";
  }).join("\n");
  out.push("@compute @workgroup_size(64) fn compute_(@builtin(global_invocation_id) which: vec3u) { let i = which.x; let room = env[4]; if (i >= room) { return; } let o = i * " + S + "u; var id = ids[i]; let steps = env[0]; let h = f_(1u); let open = env[8] == 1u; let start = vec3f(f_(12u), f_(13u), f_(14u)); let stop = vec3f(f_(16u), f_(17u), f_(18u));",
    "for (var k = 0u; k < " + plan.book.wide + "u; k++) { E[k] = f_(" + eAt + "u + k); }",
    "for (var s = 1u; s <= steps; s++) { E[0] = f_(2u) + h * f32(s); E[1] = h; let at = mix(start, stop, f32(s) / f32(steps)); E[2] = at.x; E[3] = at.y; E[4] = at.z; " + born + " if (id == 0u) { continue; }" + follow + " tick(o, id, h); " + settle + " }",
    "ids[i] = id; if (id != 0u) { show(o, id);" + (pop.isRead ? " for (var k = 0u; k < " + pop.outWide + "u; k++) { D[o + " + pop.wide + "u + k] = V[k]; }" : "") + " }" + (isHost ? " else { D[o + 7u] = 0.0; }" : ""), sinks, "}");
  return { words: out.join("\n"), state: [...binds.map((line) => "bind 1 " + line), "compute compute_"].join("\n"), isGrounded };
}

const SORT = ["struct Grain { place: vec4f, tint: vec4f, axis: vec4f, more: vec4f, lay: vec4f }", "@group(1) @binding(0) var<storage, read_write> counts: array<atomic<u32>>;", "@group(1) @binding(1) var<storage, read> grains: array<Grain>;", "@group(1) @binding(2) var<storage, read> said: array<vec4f>;", "@group(1) @binding(3) var<storage, read_write> turns: array<u32>;", "@group(1) @binding(4) var<storage, read_write> args: array<u32>;",
  "fn bucket(p: vec3f) -> u32 { if (said[0].z == 0.0) { return 0u; } let far = dot(p - said[1].xyz, said[2].xyz); return u32(clamp((11.0 - log2(max(far, 0.0625))) / 15.0, 0.0, 1.0) * " + (BUCKETS - 1) + ".0); }"].join("\n");
const SORT_STATE = ["bind 1 0 4 write", "bind 1 1 4 read", "bind 1 2 4 read", "bind 1 3 4 write", "bind 1 4 4 write", "compute compute_"].join("\n");
export const SORTS = {
  tally: SORT + "\n@compute @workgroup_size(64) fn compute_(@builtin(global_invocation_id) which: vec3u) { if (which.x >= u32(said[0].y)) { return; } let g = u32(said[0].x) + which.x; let its = grains[g].place; if (its.w > 0.0) { atomicAdd(&counts[bucket(its.xyz)], 1u); } }",
  prefix: SORT + "\n@compute @workgroup_size(1) fn compute_() { var sum = 0u; for (var k = 0u; k < " + BUCKETS + "u; k++) { let many = atomicLoad(&counts[k]); atomicStore(&counts[k], sum); sum += many; } args[0] = 6u; args[1] = sum; args[2] = 0u; args[3] = 0u; }",
  scatter: SORT + "\n@compute @workgroup_size(64) fn compute_(@builtin(global_invocation_id) which: vec3u) { if (which.x >= u32(said[0].y)) { return; } let g = u32(said[0].x) + which.x; let its = grains[g].place; if (its.w > 0.0) { turns[atomicAdd(&counts[bucket(its.xyz)], 1u)] = g; } }",
  close: "@group(1) @binding(0) var<storage, read_write> own: array<u32>;\n@compute @workgroup_size(1) fn compute_() { own[1] = own[0]; }",
};
export const sortProgram = (name) => makeProgram(name === "close" ? "bind 1 0 4 write\ncompute compute_" : SORT_STATE, SORTS[name], "particles " + name);

export class Floor {
  constructor(effect) { Object.assign(this, { effect, half: 0, cell: 1, x: 0, z: 0, left: 0, turn: 0, low: SIDE * SIDE, high: 0, isReady: false, heights: new Float32Array(SIDE * SIDE).fill(NOWHERE), owed: new Uint8Array(SIDE * SIDE), queue: new Uint16Array(SIDE * SIDE), head: 0, buffer: null }); }
  need(half) { const want = Math.min(128, Math.max(4, half)); if (want <= this.half) return; this.half = want; this.cell = (2 * want) / 92; this.forget(); }
  forget() { this.left = 0; this.head = 0; this.owed.fill(0); this.isReady = false; for (let k = 0; k < SIDE * SIDE; k++) this.owe(k); }
  owe(at) { if (this.owed[at]) return; this.owed[at] = 1; this.queue[(this.head + this.left++) % (SIDE * SIDE)] = at; }
  set(at, height) { if (this.heights[at] === height) return; this.heights[at] = height; if (at < this.low) this.low = at; if (at + 1 > this.high) this.high = at + 1; }
  measure(at) { const { x, z, cell } = this, i = at % SIDE, j = (at - i) / SIDE, spot = (n, centre) => centre - 48 + ((((n - centre + 48) % SIDE) + SIDE) % SIDE); this.set(at, this.effect.X.floor(spot(i, x) * cell, spot(j, z) * cell)); }
  bare(i, j) { const at = (((j % SIDE) + SIDE) % SIDE) * SIDE + (((i % SIDE) + SIDE) % SIDE); this.set(at, NOWHERE); this.owe(at); }
  settle(budget) {
    const { E } = this.effect, x = Math.round(E[2] / this.cell), z = Math.round(E[4] / this.cell), dx = x - this.x, dz = z - this.z;
    if (dx || dz) {
      const isFar = Math.abs(dx) >= SIDE || Math.abs(dz) >= SIDE;
      this.x = x; this.z = z;
      if (isFar) this.forget();
      else {
        for (let n = 0; n < Math.abs(dx); n++) { const i = dx > 0 ? x + 47 - n : x - 48 + n; for (let j = z - 48; j < z + 48; j++) this.bare(i, j); }
        for (let n = 0; n < Math.abs(dz); n++) { const j = dz > 0 ? z + 47 - n : z - 48 + n; for (let i = x - 48; i < x + 48; i++) this.bare(i, j); }
      }
    }
    for (let done = 0; this.left > 0 && done < 1200 && ((done & 31) !== 0 || done === 0 || budget.has()); done++) { const at = this.queue[this.head]; this.head = (this.head + 1) % (SIDE * SIDE); this.left--; this.owed[at] = 0; this.measure(at); }
    if (this.left === 0) { this.isReady = true; for (let n = 0; n < 24; n++) { this.measure(this.turn); this.turn = (this.turn + 1) % (SIDE * SIDE); } }
    this.buffer ??= new Buffer(this.heights.byteLength, this.heights);
    if (this.high > this.low) { this.buffer.write(this.low * 4, this.heights.subarray(this.low, this.high)); this.low = SIDE * SIDE; this.high = 0; }
  }
  drop() { this.buffer?.drop(); this.buffer = null; }
}
const reachOf = (data) => { const { wrap, on } = data; if (wrap) return Math.max(...[wrap].flat().map(Number)) * 1.1 + 1; const wide = on && Math.max(...[on.halfExtents, on.radius, on.r].flat().map((e) => known(e) ?? 0)); return wide ? wide * 1.3 + 8 : 32; };

class Line {
  constructor(swarm, sink, n) { Object.assign(this, { swarm, sink, n, turns: null, counts: new Buffer(BUCKETS * 4), args: new Buffer(16, new Uint32Array([6, 0, 0, 0])), said: new Buffer(48), words: new Float32Array(12), groups: [0, 0, 0], drawn: new Groups(), sign: -1, program: null, programKey: "" }); }
  sort() {
    const { swarm, words, n } = this, { room, grains } = swarm, programs = [sortProgram("tally"), sortProgram("prefix"), sortProgram("scatter")];
    if (!programs.every((one) => one.ready)) return;
    this.turns ??= new Buffer(room * 4); this.turns.room(room * 4);
    const sign = grains.gen + this.turns.gen;
    if (this.sign !== sign) { this.sign = sign; programs.forEach((program, k) => { this.groups[k] = makeGroup(program, [bufferRow(0, this.counts), bufferRow(1, grains), bufferRow(2, this.said), bufferRow(3, this.turns), bufferRow(4, this.args)], this.groups[k] || undefined); }); }
    words[0] = n * room; words[1] = room; words[2] = this.sink.blend === 1 ? 0 : 1;
    for (let k = 0; k < 3; k++) { words[4 + k] = main.eye[k]; words[8 + k] = main.ahead[k]; }
    this.said.write(0, words); this.counts.write(0, EMPTY);
    const many = Math.ceil(room / 64);
    compute(programs[0], this.groups[0], many); compute(programs[1], this.groups[1], 1); compute(programs[2], this.groups[2], many);
    this.isSorted = true;
  }
  get order() { return this.sink.order; }
  get way() { return this.sink.way; }
  item() {
    const { sink, swarm } = this, { texture } = sink, manners = mannersNow();
    if (!this.isSorted || !texture?.id || !manners) return null;
    const isTested = sink.sink.depthTest !== false, key = sink.way + isTested + sink.isPixel;
    if (this.programKey !== key) { this.programKey = key; this.program = sheetProgram("grain", sink.way, isTested, sink.isPixel); }
    if (!this.program.ready) return null;
    const group = this.drawn.find(this.program, swarm.grains.gen, this.turns.gen, manners.gen, texture.gen) || this.drawn.make(this.program, [bufferRow(10, swarm.grains), bufferRow(11, this.turns), bufferRow(12, manners), viewRow(13, texture, "2d-array")]);
    return counted(this.program, group, this.args, 0);
  }
  drop() { this.turns?.drop(); this.counts.drop(); this.args.drop(); this.said.drop(); this.drawn.drop(); for (const group of this.groups) if (group) dropId("group", group); }
}
const EMPTY = new Uint32Array(BUCKETS);

export class Swarm {
  constructor(effect, plan) {
    Object.assign(this, { effect, plan, data: plan.data, isKin: plan.data.when?.on === "lives", total: 0, banks: 1, slots: 1, S: strideOf(plan), W: plan.outWide, isSwarm: true, alive: 0, top: 0, room: 0, rows: 0, heirs: [], origin: null, sinks: null, lines: null, reach: 0, big: 1, owed: 0, nextBurst: null, isOpen: false, isKilled: false, want: 0, many: 0, head: 0, steps: 0, since: 0, last: 0, serial: 1, start: new Float64Array(3), R: new Float64Array(6), D: null, ids: null, grains: null, own: null, env: null, group: 0, sign: -1, program: null, programPlan: null, isShown: false, closeGroup: 0 });
    this.most = Math.min(this.data.max ?? Infinity, SWARM_CAPS[desk.quality] ?? 120000);
    this.long = plan.life ? plan.life[1] : this.data.floor === "die" ? STANDING : Infinity;
    this.isLasting = !plan.life && !this.data.when && this.data.floor !== "die" && Boolean(this.data.rate || plan.burst?.every);
  }
  get per() { return this.banks * this.slots * this.plan.whenCount[1]; }
  fitKin() {
    const { plan, data, origin, R } = this, first = origin.plan.life?.[0];
    this.banks = first ? Math.min(4, Math.ceil(plan.life[1] / Math.max(0.05, first)) + 1) : origin.data.floor === "die" ? 2 : 1;
    const want = data.when.rate === null ? 1 : Math.ceil(Math.max(0, R[2]) * plan.life[1] * 1.1) + 1;
    if (want > this.slots) this.slots = this.slots > 1 ? Math.ceil(want * 1.25) : want;
  }
  get flow() {
    const { data, plan, R } = this;
    if (this.isKin && data.when.rate !== null) return this.origin.expected * Math.max(0, R[2]) * plan.whenCount[1];
    if (data.when) return this.origin.flow * plan.whenCount[1];
    const turn = plan.life ? Math.max(0.05, (plan.life[0] + plan.life[1]) / 2) : 0.5;
    return data.count ? this.want / turn : data.rate ? R[1] : plan.burst.count[1] / turn;
  }
  get expected() {
    const { data, plan, R } = this, mean = plan.life ? (plan.life[0] + plan.life[1]) / 2 : 0;
    if (this.isLasting) return Math.min(this.most, this.total);
    return Math.min(this.most, Math.round(data.when ? (this.isKin && data.when.rate !== null ? this.origin.expected * Math.max(0, R[2]) : this.origin.flow) * mean * (data.when.probability ?? 1) * (plan.whenCount[0] + plan.whenCount[1]) / 2 : data.count ? this.want : data.rate ? R[1] * mean : (plan.burst.count[0] + plan.burst.count[1]) / 2));
  }
  needed() {
    const { data, plan, R } = this;
    if (this.isKin) { this.fitKin(); return this.origin.room * this.per; }
    if (data.when) return this.flow * plan.life[1] * 1.1 + (this.origin.plan.burst ? this.origin.plan.burst.count[1] * plan.whenCount[1] : 0) + 64;
    if (data.count) return this.want;
    if (this.isLasting) return Math.min(this.most, this.total + R[1] + 64);
    if (!plan.life && data.rate) return R[1] * STANDING + 64;
    if (!plan.life && plan.burst.every) return (plan.burst.count[1] * STANDING) / Math.max(0.05, plan.burst.every[0]) + 64;
    return (data.rate ? R[1] * plan.life[1] * 1.15 + 64 : 0) + (plan.burst ? plan.burst.count[1] * (plan.burst.every ? Math.ceil(plan.life[1] / Math.max(0.05, plan.burst.every[0])) + 1 : 1) : 0);
  }
  grow() {
    const want = Math.min(this.most, Math.ceil(this.needed()));
    if (want > this.room) {
      const room = Math.ceil(Math.max(64, Math.min(this.most, this.room ? want * 1.25 : want)) / 64) * 64, had = this.room, carry = (from, bytes) => { const next = new Buffer(bytes); if (from) { desk.engine.draw_copy(true, from.id, next.id); from.drop(); } return next; };
      this.D = carry(this.D, room * this.S * 4); this.ids = carry(this.ids, room * 4);
      this.grains?.drop(); this.grains = new Buffer(room * GRAIN_BYTES * Math.max(1, this.data.render.length));
      this.room = room; if (!this.data.count) this.head = (this.isLasting ? this.total - this.many : had) % room;
    }
    if (!this.isLeaving) return;
    const rows = Math.ceil(Math.min(16384, Math.max(256, this.flow / 8 + (this.plan.burst ? this.plan.burst.count[1] : 0))));
    if (rows > this.rows) { this.rows = rows; this.own?.drop(); this.own = new Buffer((4 + rows * (this.S + 1)) * 4); }
  }
  emit(dt) {
    const { effect, plan, data, R } = this, t = effect.time, { window } = data;
    plan.emit(effect.plan.constants, effect.P, effect.E, effect.X, R);
    if (data.when) { this.isOpen = !(this.isKin && data.when.rate !== null && effect.isStopping); return; }
    this.isOpen = !(effect.isStopping || t < R[3] || (window && (t < window[0] || t > window[1])));
    if (!this.isOpen) { if (effect.isStopping && !plan.life) this.isKilled = true; return; }
    if (data.count) { this.want = Math.max(0, Math.min(this.most, Math.round(R[0]))); this.last = t; }
    let more = 0;
    if (data.rate) { this.owed += Math.max(0, R[1]) * dt; const n = Math.floor(this.owed); this.owed -= n; more += n; }
    if (plan.burst) {
      this.nextBurst ??= Math.max(R[3], window?.[0] ?? 0);
      for (let guard = 8; t >= this.nextBurst && guard > 0; guard--) { const turn = ++effect.serial; more += rounded(plan.burst.count, roll(effect.seed ^ plan.salt, turn)); this.nextBurst = plan.burst.every ? this.nextBurst + Math.max(1e-3, plan.burst.every[0] + (plan.burst.every[1] - plan.burst.every[0]) * roll(effect.seed ^ plan.salt, turn + 0x10000)) : Infinity; }
    }
    if (this.isLasting) more = Math.min(more, this.most - this.total);
    if (more > 0) { this.many += more; this.total += more; this.last = t; }
  }
  tick(h) {
    const { E, time } = this.effect;
    if (this.steps === 0) { this.since = time - h; for (let k = 0; k < 3; k++) this.start[k] = E[2 + k] - E[5 + k] * h; }
    this.steps++;
  }
  get isSpent() {
    const { data, effect, R } = this;
    if (data.when) return this.origin.isOver;
    if (effect.isStopping || (data.window && effect.time > data.window[1])) return true;
    return !data.count && !data.rate && this.nextBurst === Infinity && effect.time >= R[3];
  }
  get isOver() { const { effect } = this; if (!this.isSpent) return false; if (this.isKilled) return this.steps === 0; return effect.time > (this.data.when ? this.origin.last + (this.origin.isKilled ? 0 : this.origin.long) : this.last) + this.long; }
  clear() { if (this.ids) this.ids.write(0, new Uint32Array(this.room)); if (this.own) this.own.write(0, new Uint32Array(4)); this.owed = 0; this.nextBurst = null; this.many = 0; this.total = 0; this.head = 0; this.steps = 0; this.last = 0; this.isKilled = false; }
  prepare() {
    if (this.programPlan === this.plan) return;
    const { plan, effect } = this;
    this.isLeaving = this.heirs.some((heir) => !heir.isKin); this.isHost = this.heirs.some((heir) => heir.isKin);
    const its = simWords(plan, effect.plan, { hasHeirs: this.isLeaving, isHost: this.isHost }, this.origin?.plan ?? null);
    this.programPlan = plan; this.isGrounded = its.isGrounded; this.program = makeProgram(its.state, its.words, effect.where + ", pop " + plan.name); this.sign = -1;
    if (its.isGrounded) { effect.floor ??= new Floor(effect); effect.floor.need(reachOf(plan.data)); }
  }
  advance() {
    this.prepare();
    const { effect, program, origin } = this;
    if (program.lost) throw new Error("pop " + this.plan.name + " cannot run on the graphics card and runs on the processor");
    if (this.steps === 0 || !program.ready || (this.isGrounded && !effect.floor.isReady) || (origin && !(this.isKin ? origin.D : origin.own))) return false;
    this.grow();
    if (!this.room) { this.steps = 0; return false; }
    this.tellEnv();
    const { env, floor } = { env: this.env, floor: this.isGrounded ? effect.floor.buffer : null }, rows = [bufferRow(0, this.D), bufferRow(1, this.ids), bufferRow(2, this.grains), bufferRow(3, env)];
    let sign = this.D.gen + this.ids.gen + this.grains.gen + env.gen;
    if (floor) { rows.push(bufferRow(4, floor)); sign += floor.gen; }
    if (this.isLeaving) { rows.push(bufferRow(5, this.own)); sign += this.own.gen; }
    if (origin) { const from = this.isKin ? origin.D : origin.own; rows.push(bufferRow(6, from)); sign += from.gen; }
    if (sign !== this.sign) { this.sign = sign; this.group = makeGroup(program, rows, this.group || undefined); }
    if (!compute(program, this.group, Math.ceil(this.room / 64))) return false;
    this.head = (this.head + this.many) % this.room; this.many = 0; this.steps = 0;
    return true;
  }
  tellEnv() {
    const { effect, plan, data } = this, { eAt, pAt, mAt, sAt } = layoutOf(effect.plan), size = sAt + SINK * data.render.length, tables = tablesOf(effect.plan);
    if (!this.words || this.words.length !== size) { this.words = new Float32Array(size); this.whole = new Uint32Array(this.words.buffer); }
    const { words: f, whole: u } = this, steps = Math.min(16, this.steps), since = Math.max(this.since, effect.time - 0.5), floor = this.isGrounded ? effect.floor : null;
    if (this.many > this.room) this.many = this.room;
    u[0] = steps; f[1] = (effect.time - since) / steps; f[2] = since; u[3] = this.serial >>> 0; this.serial = (this.serial + this.room * (steps + 1)) >>> 0;
    u[4] = this.room; u[5] = this.isOpen ? this.want : NONE; u[6] = this.head; u[7] = this.many; u[8] = this.isKilled ? 2 : this.isOpen ? 1 : 0; u[9] = effect.seed >>> 0; f[10] = this.R[5]; f[11] = this.R[4];
    for (let k = 0; k < 3; k++) { f[12 + k] = this.start[k]; f[16 + k] = effect.E[2 + k]; }
    if (floor) { f[20] = floor.cell; f[21] = floor.x; f[22] = floor.z; }
    u[15] = Math.max(0, this.total - this.many);
    if (this.isKin) { u[19] = this.per; f[23] = Math.max(0, this.R[2]); u[24] = this.banks; u[25] = this.slots; }
    f.set(effect.E, eAt); f.set(effect.P, pAt);
    const m = effect.M.elements;
    for (let c = 0; c < 4; c++) for (let k = 0; k < 3; k++) f[mAt + 3 * c + k] = m[4 * c + k];
    this.sinks.forEach((painter, n) => {
      const at = sAt + SINK * n, { sink, layers } = painter, axis = sink.align === "axis" ? numbersOf(sink.axis) ?? [0, 1, 0] : null, long = axis ? Math.hypot(axis[0], axis[1], axis[2]) || 1 : 1;
      f[at] = painter.manner; u[at + 1] = Math.min(8, layers.length); f[at + 2] = sink.stretch ?? 0;
      if (axis) for (let k = 0; k < 3; k++) f[at + 4 + k] = axis[k] / long;
      for (let k = 0; k < Math.min(8, layers.length); k++) f[at + 8 + k] = layers[k];
    });
    const whole = 4 * (size + tables.data.length);
    this.env ??= new Buffer(whole); this.env.room(whole);
    if (this.tables !== tables || this.tablesGen !== this.env.gen || this.tablesAt !== size) { this.tables = tables; this.tablesGen = this.env.gen; this.tablesAt = size; if (tables.data.length) this.env.write(size * 4, tables.data); }
    this.env.write(0, f);
  }
  close() {
    if (!this.own) return;
    const program = sortProgram("close");
    if (this.closeSign !== this.own.gen) { this.closeSign = this.own.gen; this.closeGroup = makeGroup(program, [bufferRow(0, this.own)], this.closeGroup || undefined); }
    compute(program, this.closeGroup, 1);
  }
  linesNow() { return (this.lines ??= this.sinks.map((sink, n) => new Line(this, sink, n))); }
  leave() { for (const line of this.lines ?? []) line.drop(); for (const its of [this.D, this.ids, this.grains, this.own, this.env]) its?.drop(); for (const group of [this.group, this.closeGroup]) if (group) dropId("group", group); this.D = this.ids = this.grains = this.own = this.env = this.lines = null; this.room = 0; }
}

const deep = (swarm) => { let k = 0; for (let at = swarm.origin; at; at = at.origin) k++; return k; };
export function settleFloors(effects, budget) { for (const effect of effects) if (effect.floor && !effect.isOff && (effect.place === null || effect.place === desk.place)) effect.floor.settle(budget); }
export function runSwarms(effects) {
  for (const effect of effects) {
    if (!effect.hasSwarm || effect.isOff || (effect.place !== null && effect.place !== desk.place)) continue;
    try {
      effect.swarms ??= effect.crowds.filter((crowd) => crowd.isSwarm).sort((a, b) => deep(a) - deep(b));
      for (const swarm of effect.swarms) swarm.didRun = swarm.advance();
      for (const swarm of effect.swarms) { if (swarm.didRun) swarm.close(); if (swarm.isShown && swarm.grains) for (const line of swarm.linesNow()) if (line.sink.texture) line.sort(); }
    } catch (error) { tell(error, effect.where); effect.stopSwarms(); }
  }
}
