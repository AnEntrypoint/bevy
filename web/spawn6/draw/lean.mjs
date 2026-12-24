const SAME = 1e-4, SLIM = 0.35, FEW = 0.06, BOTH = 0.45;

function pieces(shape) {
  const { positions: p } = shape, corners = shape.indices ?? Uint32Array.from({ length: p.length / 3 }, (_, i) => i), many = corners.length / 3, seats = new Map(), root = [], find = (k) => { while (root[k] !== k) k = root[k] = root[root[k]]; return k; };
  const seat = Array.from(corners, (v) => { const key = Math.round(p[3 * v] / SAME) + "," + Math.round(p[3 * v + 1] / SAME) + "," + Math.round(p[3 * v + 2] / SAME); let at = seats.get(key); if (at === undefined) { seats.set(key, (at = root.length)); root.push(at); } return at; });
  for (let i = 0; i < many; i++) for (const k of [1, 2]) root[find(seat[3 * i + k])] = find(seat[3 * i]);
  const lots = new Map();
  for (let i = 0; i < many; i++) { const key = find(seat[3 * i]); if (!lots.has(key)) lots.set(key, []); lots.get(key).push(corners[3 * i], corners[3 * i + 1], corners[3 * i + 2]); }
  return [...lots.values()].map((list) => measured(shape, list));
}
function measured(shape, list) {
  const { positions: p, colours } = shape, wide = colours ? colours.length / (p.length / 3) : 0, colour = [0, 0, 0], middle = [0, 0, 0];
  let area = 0, side = 0, top = 0, px = 0, py = 0, pz = 0, low = Infinity, high = -Infinity;
  for (let i = 0; i < list.length; i += 3) {
    const [a, b, c] = [3 * list[i], 3 * list[i + 1], 3 * list[i + 2]], ux = p[b] - p[a], uy = p[b + 1] - p[a + 1], uz = p[b + 2] - p[a + 2], vx = p[c] - p[a], vy = p[c + 1] - p[a + 1], vz = p[c + 2] - p[a + 2];
    const x = uy * vz - uz * vy, y = uz * vx - ux * vz, z = ux * vy - uy * vx, size = Math.hypot(x, y, z) / 2;
    px += x / 2; py += y / 2; pz += z / 2;
    area += size; side += Math.hypot(x, z) / 2; top += Math.abs(y) / 2;
    for (let k = 0; k < 3; k++) { middle[k] += (size * (p[a + k] + p[b + k] + p[c + k])) / 3; if (wide) colour[k] += (size * (colours[wide * list[i] + k] + colours[wide * list[i + 1] + k] + colours[wide * list[i + 2] + k])) / 3; else colour[k] += size; }
    for (const v of [a, b, c]) { if (p[v + 1] < low) low = p[v + 1]; if (p[v + 1] > high) high = p[v + 1]; }
  }
  if (area > 0) for (let k = 0; k < 3; k++) { colour[k] /= area; middle[k] /= area; }
  if (list.length > 6 && Math.hypot(px, pz) < 0.3 * side) side /= 2;
  if (list.length > 6 && Math.abs(py) < 0.3 * top) top /= 2;
  return { list, area, side, top, low, high, colour, middle, isUp: side >= top };
}
const alike = (a, b) => a.isUp === b.isUp && Math.hypot(a.colour[0] - b.colour[0], a.colour[1] - b.colour[1], a.colour[2] - b.colour[2]) < 0.2 && Math.abs(a.low - b.low) + Math.abs(a.high - b.high) < 0.3 * Math.max(a.high - a.low, b.high - b.low) + 0.01;

const LANES = [["positions", 3], ["normals", 3], ["uvs", 2], ["colours", 0], ["surface", 4], ["glow", 3]];
class Sheet {
  constructor(shape) { this.shape = shape; this.out = {}; this.indices = []; this.count = 0; const many = shape.positions.length / 3; this.lanes = LANES.filter(([name]) => shape[name]).map(([name, size]) => [name, size || shape[name].length / many]); for (const [name] of this.lanes) this.out[name] = []; }
  corner(from, x, y, z) { for (const [name, size] of this.lanes) { if (name === "positions") this.out.positions.push(x, y, z); else for (let k = 0; k < size; k++) this.out[name].push(this.shape[name][size * from + k]); } return this.count++; }
  face(a, b, c) { this.indices.push(a, b, c); }
  done() { const { out, shape } = this, made = { indices: Uint32Array.from(this.indices) }; for (const [name] of this.lanes) made[name] = Float32Array.from(out[name]); if (shape.sways !== undefined) made.sways = shape.sways; return made; }
}
const nearestOf = (p, list, x, y, z) => { let best = list[0], least = Infinity; for (const v of list) { const away = (p[3 * v] - x) ** 2 + (p[3 * v + 1] - y) ** 2 + (p[3 * v + 2] - z) ** 2; if (away < least) { least = away; best = v; } } return best; };

function blade(sheet, piece, area, isLast) {
  const { positions: p } = sheet.shape, { list, low, high } = piece, tall = Math.max(1e-5, high - low), feet = [0, 0, 0], tips = [0, 0, 0];
  for (const v of list) { const end = p[3 * v + 1] < low + 0.3 * tall ? feet : p[3 * v + 1] > high - 0.3 * tall ? tips : null; if (end) { end[0] += p[3 * v]; end[1] += p[3 * v + 2]; end[2]++; } }
  for (const end of [feet, tips]) { end[0] /= end[2]; end[1] /= end[2]; }
  let xx = 0, zz = 0, xz = 0;
  const off = (v) => { const t = (p[3 * v + 1] - low) / tall; return [p[3 * v] - feet[0] - t * (tips[0] - feet[0]), p[3 * v + 2] - feet[1] - t * (tips[1] - feet[1])]; };
  for (const v of list) { const [x, z] = off(v); xx += x * x; zz += z * z; xz += x * z; }
  const turn = Math.atan2(2 * xz, xx - zz) / 2, ux = Math.cos(turn), uz = Math.sin(turn), wide = [0, 0];
  for (const v of list) { const [x, z] = off(v), at = Math.abs(x * ux + z * uz), end = p[3 * v + 1] < low + 0.3 * tall ? 0 : p[3 * v + 1] > high - 0.3 * tall ? 1 : -1; if (end >= 0 && at > wide[end]) wide[end] = at; }
  const mean = area / tall, sum = wide[0] + wide[1] || 1, isPoint = isLast || Math.min(...wide) < SLIM * Math.max(...wide), broad = wide[0] >= wide[1] ? 0 : 1;
  const half = isPoint ? (broad ? [0, 2 * mean] : [2 * mean, 0]) : [(2 * mean * wide[0]) / sum, (2 * mean * wide[1]) / sum], ends = [[feet, low, half[0] / 2], [tips, high, half[1] / 2]];
  const put = (k, by) => { const [at, y, w] = ends[k], x = at[0] + by * ux * w, z = at[1] + by * uz * w; return sheet.corner(nearestOf(p, list, at[0] + by * ux * wide[k], y, at[1] + by * uz * wide[k]), x, y, z); };
  const [a, b, c] = [3 * list[0], 3 * list[1], 3 * list[2]], way = (p[b + 1] - p[a + 1]) * (p[c + 2] - p[a + 2]) - (p[b + 2] - p[a + 2]) * (p[c + 1] - p[a + 1]), ahead = (p[b] - p[a]) * (p[c + 1] - p[a + 1]) - (p[b + 1] - p[a + 1]) * (p[c] - p[a]), isTurned = way * -uz + ahead * ux < 0;
  const face = (i, j, k) => (isTurned ? sheet.face(i, k, j) : sheet.face(i, j, k));
  if (isPoint) { if (broad) face(put(0, 0), put(1, 1), put(1, -1)); else face(put(0, -1), put(0, 1), put(1, 0)); return; }
  const s = [put(0, -1), put(0, 1), put(1, 1), put(1, -1)];
  face(s[0], s[1], s[2]); face(s[0], s[2], s[3]);
}
function patch(sheet, piece, area, isLast) {
  const { positions: p } = sheet.shape, { list, middle } = piece, [a, b, c] = [3 * list[0], 3 * list[1], 3 * list[2]], isDown = (p[b + 2] - p[a + 2]) * (p[c] - p[a]) - (p[b] - p[a]) * (p[c + 2] - p[a + 2]) < 0, many = isLast ? 3 : 4, out = isLast ? Math.sqrt(area / 1.299038) : Math.sqrt(area / 2), s = [];
  for (let k = 0; k < many; k++) { const turn = (-k * 2 * Math.PI) / many, x = middle[0] + Math.cos(turn) * out, z = middle[2] + Math.sin(turn) * out; s.push(sheet.corner(nearestOf(p, list, x, middle[1], z), x, middle[1], z)); }
  for (let k = 2; k < many; k++) if (isDown) sheet.face(s[0], s[k], s[k - 1]); else sheet.face(s[0], s[k - 1], s[k]);
}

export function leaner(shape, isLast = false) {
  if (!shape.positions.length || shape.uvs1 || shape.joints) return null;
  const all = pieces(shape), whole = all.reduce((sum, its) => sum + its.area, 0), lots = [];
  if (!(whole > 0)) return null;
  for (const its of all.sort((a, b) => b.area - a.area)) { const lot = lots.find((one) => alike(one[0], its)); if (lot) lot.push(its); else lots.push([its]); }
  const sheet = new Sheet(shape);
  for (const lot of lots) {
    if (lots.length > 1 && lot.reduce((total, its) => total + its.area, 0) < FEW * whole) continue;
    const keep = lot.length === 1 ? 1 : Math.max(1, Math.ceil(lot.length / (isLast ? 4 : 2))), kept = Array.from({ length: keep }, (_, k) => lot[Math.floor((k * lot.length) / keep)]), more = (name) => lot.reduce((total, its) => total + its[name], 0) / (kept.reduce((total, its) => total + its[name], 0) || 1), up = more("side"), over = more("top");
    for (const its of kept) { if (its.isUp || its.side > BOTH * its.top) blade(sheet, its, its.side * up, isLast); if (!its.isUp || its.top > BOTH * its.side) patch(sheet, its, its.top * over, isLast); }
  }
  const had = (shape.indices ? shape.indices.length : shape.positions.length / 3) / 3;
  return sheet.count && sheet.indices.length / 3 <= 0.7 * had ? sheet.done() : null;
}
export function broadest(shape) {
  let most = 0;
  for (const { list } of pieces(shape)) { let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity; for (const v of list) { const x = shape.positions[3 * v], z = shape.positions[3 * v + 2]; if (x < x0) x0 = x; if (x > x1) x1 = x; if (z < z0) z0 = z; if (z > z1) z1 = z; } most = Math.max(most, x1 - x0, z1 - z0); }
  return most;
}
export const sideOf = (shape) => pieces(shape).reduce((sum, its) => sum + its.side, 0);
