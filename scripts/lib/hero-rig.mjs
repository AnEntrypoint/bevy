import fs from 'node:fs';

const WIDTH = { SCALAR: 1, VEC2: 2, VEC3: 3, VEC4: 4, MAT4: 16 };
const READ = {
  5120: { size: 1, full: 127, get: 'getInt8' },
  5121: { size: 1, full: 255, get: 'getUint8' },
  5122: { size: 2, full: 32767, get: 'getInt16' },
  5123: { size: 2, full: 65535, get: 'getUint16' },
  5125: { size: 4, full: 4294967295, get: 'getUint32' },
  5126: { size: 4, full: 1, get: 'getFloat32' },
};
const WRITE = { 5123: 'setUint16', 5125: 'setUint32', 5126: 'setFloat32' };
const LEGS = [['LeftUpLeg', 'LeftLeg'], ['LeftLeg', 'LeftFoot'], ['LeftFoot', 'LeftToeBase'], ['RightUpLeg', 'RightLeg'], ['RightLeg', 'RightFoot'], ['RightFoot', 'RightToeBase']];
const BIND_SLACK = 0.01;
const HIGHEST_ANKLE = 0.14;
const WIDEST_LEG = 0.14;
const NEXT = {
  Hips: 'Spine', Spine: 'Spine1', Spine1: 'Spine2', Spine2: 'Neck', Neck: 'Head', Head: 'Head_end',
  LeftShoulder: 'LeftArm', LeftArm: 'LeftForeArm', LeftForeArm: 'LeftHand', LeftHand: 'LeftHand_end',
  RightShoulder: 'RightArm', RightArm: 'RightForeArm', RightForeArm: 'RightHand', RightHand: 'RightHand_end',
  LeftUpLeg: 'LeftLeg', LeftLeg: 'LeftFoot', LeftFoot: 'LeftToeBase', LeftToeBase: 'LeftToeBase_end',
  RightUpLeg: 'RightLeg', RightLeg: 'RightFoot', RightFoot: 'RightToeBase', RightToeBase: 'RightToeBase_end',
};
const TRUNK = { Hips: 0.75, Spine: 0.75, Spine1: 0.75, Spine2: 0.45 };
const SPINE_SHARES = { Spine: 0.22, Spine1: 0.46, Spine2: 0.72 };
const COLLAR_SHARE = 0.35;
const TOE_SHARE = 0.62;
const CELLS_HIGH = 110;
const BLEND_SHARE = 0.022;
const SMOOTHINGS = 6;
const HELD = 1;
const CUT = 2;
const severed = (a, b) => (a === CUT && b === 0) || (a === 0 && b === CUT);
const SMALLEST_WEIGHT = 0.02;
const FULL_SCALE = 0.01;
const ARM_DROOP = 0.12;
const CHIN = [-0.02, 0.03];
const HEADLESS = /Arm|Hand|Shoulder|Spine|Hips|Leg|Foot|Toe/;
const STEPS = [];
for (let x = -1; x <= 1; x++) for (let y = -1; y <= 1; y++) for (let z = -1; z <= 1; z++) if (x || y || z) STEPS.push([x, y, z, [0, 10, 14, 17][Math.abs(x) + Math.abs(y) + Math.abs(z)]]);

export const multiply = (a, b) => {
  const out = new Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) out[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  return out;
};
export const moved = (m, [x, y, z]) => [0, 1, 2].map((r) => m[r] * x + m[4 + r] * y + m[8 + r] * z + m[12 + r]);
export const inverted = (m) => {
  const [a, b, c, d, e, f, g, h, i] = [m[0], m[4], m[8], m[1], m[5], m[9], m[2], m[6], m[10]];
  const det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
  const n = [e * i - f * h, f * g - d * i, d * h - e * g, c * h - b * i, a * i - c * g, b * g - a * h, b * f - c * e, c * d - a * f, a * e - b * d].map((v) => v / det);
  const t = [0, 1, 2].map((r) => -(n[r] * m[12] + n[3 + r] * m[13] + n[6 + r] * m[14]));
  return [n[0], n[1], n[2], 0, n[3], n[4], n[5], 0, n[6], n[7], n[8], 0, ...t, 1];
};
export const turnBy = ([ax, ay, az, aw], [bx, by, bz, bw]) => [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz];
export const unturned = ([x, y, z, w]) => [-x, -y, -z, w];
export const placedAt = ([x, y, z], [i, j, k, w], [sx, sy, sz]) => [
  (1 - 2 * (j * j + k * k)) * sx, 2 * (i * j + k * w) * sx, 2 * (i * k - j * w) * sx, 0,
  2 * (i * j - k * w) * sy, (1 - 2 * (i * i + k * k)) * sy, 2 * (j * k + i * w) * sy, 0,
  2 * (i * k + j * w) * sz, 2 * (j * k - i * w) * sz, (1 - 2 * (i * i + j * j)) * sz, 0, x, y, z, 1,
];
const minus = (a, b) => a.map((v, i) => v - b[i]);
const between = (a, b, share) => a.map((v, i) => v + (b[i] - v) * share);
const unit = (v) => { const length = Math.hypot(...v) || 1; return v.map((x) => x / length); };
const apart = (a, b) => Math.hypot(...minus(a, b));
const localOf = (node) => node.matrix || placedAt(node.translation || [0, 0, 0], node.rotation || [0, 0, 0, 1], node.scale || [1, 1, 1]);

export function readGlb(file) {
  const bytes = fs.readFileSync(file);
  if (bytes.toString('latin1', 0, 4) !== 'glTF') throw new Error(file + ' is not a glb');
  const length = bytes.readUInt32LE(12);
  return { gltf: JSON.parse(bytes.toString('utf8', 20, 20 + length)), bin: Buffer.from(bytes.subarray(28 + length, 28 + length + bytes.readUInt32LE(20 + length))) };
}

export function glbBytes({ gltf, bin }) {
  const json = Buffer.from(JSON.stringify(gltf), 'utf8');
  const text = Buffer.concat([json, Buffer.alloc((4 - (json.length % 4)) % 4, 0x20)]);
  const head = Buffer.alloc(20);
  head.write('glTF', 0, 'latin1');
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(28 + text.length + bin.length, 8);
  head.writeUInt32LE(text.length, 12);
  head.write('JSON', 16, 'latin1');
  const middle = Buffer.alloc(8);
  middle.writeUInt32LE(bin.length, 0);
  middle.write('BIN\0', 4, 'latin1');
  return Buffer.concat([head, text, middle, bin]);
}

function layout({ gltf, bin }, index) {
  const accessor = gltf.accessors[index];
  const view = gltf.bufferViews[accessor.bufferView];
  const width = WIDTH[accessor.type];
  const { size } = READ[accessor.componentType];
  const start = (view.byteOffset || 0) + (accessor.byteOffset || 0);
  return { accessor, width, size, start, stride: view.byteStride || width * size, data: new DataView(bin.buffer, bin.byteOffset, bin.byteLength) };
}

export function values(glb, index) {
  const { accessor, width, size, start, stride, data } = layout(glb, index);
  const { get, full } = READ[accessor.componentType];
  const scale = accessor.normalized ? 1 / full : 1;
  const out = new Float64Array(accessor.count * width);
  for (let i = 0; i < accessor.count; i++) for (let c = 0; c < width; c++) out[i * width + c] = data[get](start + i * stride + c * size, true) * scale;
  return out;
}

function overwrite(glb, index, type, componentType, rows) {
  const { accessor, width, size, start, stride, data } = layout(glb, index);
  if (accessor.type !== type || accessor.componentType !== componentType || accessor.count * width !== rows.length) throw new Error('accessor ' + index + ' does not hold ' + rows.length + ' ' + type + ' values of type ' + componentType);
  for (let i = 0; i < accessor.count; i++) for (let c = 0; c < width; c++) data[WRITE[componentType]](start + i * stride + c * size, rows[i * width + c], true);
}

export function worldsOf(gltf) {
  const parents = new Array(gltf.nodes.length).fill(-1);
  gltf.nodes.forEach((node, at) => (node.children || []).forEach((child) => { parents[child] = at; }));
  const worlds = new Array(gltf.nodes.length);
  const world = (at) => (worlds[at] ||= parents[at] < 0 ? localOf(gltf.nodes[at]) : multiply(world(parents[at]), localOf(gltf.nodes[at])));
  gltf.nodes.forEach((_, at) => world(at));
  return { worlds, parents };
}

export function skinnedBody(glb) {
  const { gltf } = glb;
  const { worlds, parents } = worldsOf(gltf);
  const palette = [];
  const corners = [];
  const triangles = [];
  for (const [at, node] of gltf.nodes.entries()) {
    if (node.mesh === undefined) continue;
    const skin = node.skin === undefined ? null : gltf.skins[node.skin];
    const binds = skin && skin.inverseBindMatrices !== undefined ? values(glb, skin.inverseBindMatrices) : null;
    const bind = (k) => (binds ? Array.from(binds.subarray(k * 16, k * 16 + 16)) : placedAt([0, 0, 0], [0, 0, 0, 1], [1, 1, 1]));
    const under = (joint, top) => { for (let up = parents[joint]; up >= 0; up = parents[up]) if (up === top) return true; return false; };
    const root = skin ? skin.joints.findIndex((joint) => !skin.joints.some((other) => under(joint, other))) : -1;
    const placed = binds && root >= 0 ? multiply(worlds[skin.joints[root]], bind(root)) : worlds[at];
    const unplaced = inverted(placed);
    const first = palette.length;
    if (skin) skin.joints.forEach((joint, k) => palette.push({ node: joint, inverse: multiply(bind(k), unplaced) }));
    else palette.push({ node: at, inverse: unplaced });
    for (const primitive of gltf.meshes[node.mesh].primitives) {
      if ((primitive.mode ?? 4) !== 4) continue;
      const { POSITION, JOINTS_0, WEIGHTS_0 } = primitive.attributes;
      const positions = values(glb, POSITION);
      const joints = JOINTS_0 === undefined ? null : values(glb, JOINTS_0);
      const weights = WEIGHTS_0 === undefined ? null : values(glb, WEIGHTS_0);
      const base = corners.length;
      for (let v = 0; v < positions.length / 3; v++) {
        const own = skin && joints && weights ? Array.from(weights.subarray(v * 4, v * 4 + 4)) : [0, 0, 0, 0];
        const total = own.reduce((sum, w) => sum + w, 0);
        const known = total > 1e-6 && own.every((w, k) => w <= 0 || joints[v * 4 + k] < skin.joints.length);
        corners.push({
          at: moved(placed, [positions[v * 3], positions[v * 3 + 1], positions[v * 3 + 2]]),
          slots: known ? [0, 1, 2, 3].map((k) => (joints[v * 4 + k] < skin.joints.length ? first + joints[v * 4 + k] : first)) : [first, first, first, first],
          weights: known ? own.map((w) => w / total) : [1, 0, 0, 0],
        });
      }
      const order = primitive.indices === undefined ? Array.from({ length: positions.length / 3 }, (_, i) => i) : values(glb, primitive.indices);
      for (const i of order) triangles.push(base + i);
    }
  }
  return { worlds, parents, palette, corners, triangles };
}

export function isHumanoid(gltf) {
  const names = new Set(gltf.nodes.map((node) => node.name));
  return ['Hips', 'LeftToeBase', 'RightToeBase'].every((name) => names.has(name));
}

export function walksLikeAHuman(glb) {
  const { worlds, palette, corners } = skinnedBody(glb);
  let low = Infinity;
  let high = -Infinity;
  for (const { at } of corners) { low = Math.min(low, at[1]); high = Math.max(high, at[1]); }
  const height = high - low;
  if (!(height > 0)) return false;
  const slack = BIND_SLACK * Math.max(1, height);
  if (!palette.every(({ node, inverse }) => multiply(worlds[node], inverse).every((v, i) => Math.abs(v - (i % 5 === 0 ? 1 : 0)) <= slack))) return false;
  const place = (name) => { const at = glb.gltf.nodes.findIndex((node) => node.name === name); return at < 0 ? null : { at, spot: worlds[at].slice(12, 15) }; };
  if (!['LeftFoot', 'RightFoot'].every((name) => { const foot = place(name); return foot && foot.spot[1] - low <= height * HIGHEST_ANKLE; })) return false;
  const legs = new Map();
  for (const [from, to] of LEGS) { const [a, b] = [place(from), place(to)]; if (a && b) legs.set(a.at, [a.spot, b.spot]); }
  let off = 0;
  let total = 0;
  for (const { at, slots, weights } of corners) {
    for (let k = 0; k < 4; k++) {
      const leg = weights[k] > 0 && legs.get(palette[slots[k]].node);
      if (!leg) continue;
      const along = minus(leg[1], leg[0]);
      const share = Math.min(1, Math.max(0, minus(at, leg[0]).reduce((sum, v, i) => sum + v * along[i], 0) / Math.max(1e-12, along.reduce((sum, v) => sum + v * v, 0))));
      off += weights[k] * apart(at, between(leg[0], leg[1], share));
      total += weights[k];
    }
  }
  return total > 0 && off / total <= height * WIDEST_LEG;
}

class Solid {
  constructor(positions, triangles, low, high) {
    this.cell = (high[1] - low[1]) / CELLS_HIGH;
    this.low = low.map((v) => v - 2 * this.cell);
    this.size = high.map((v, i) => Math.ceil((v - this.low[i]) / this.cell) + 3);
    const [w, h, d] = this.size;
    this.steps = STEPS.map(([x, y, z, cost]) => [x + y * w + z * w * h, cost]);
    this.filled = new Uint8Array(w * h * d).fill(1);
    const shell = new Uint8Array(w * h * d);
    for (let t = 0; t < triangles.length; t += 3) {
      const [a, b, c] = [0, 1, 2].map((k) => Array.from(positions.subarray(triangles[t + k] * 3, triangles[t + k] * 3 + 3)));
      const steps = Math.max(1, Math.ceil(Math.max(apart(a, b), apart(b, c), apart(c, a)) / (this.cell * 0.5)));
      for (let i = 0; i <= steps; i++) for (let j = 0; j <= steps - i; j++) shell[this.at(a.map((v, k) => v + ((b[k] - v) * i + (c[k] - v) * j) / steps))] = 1;
    }
    const open = [0];
    this.filled[0] = 0;
    while (open.length > 0) {
      const at = open.pop();
      const x = at % w;
      const y = Math.floor(at / w) % h;
      const z = Math.floor(at / (w * h));
      for (const [dx, dy, dz, cost] of STEPS) {
        if (cost !== 10 || x + dx < 0 || y + dy < 0 || z + dz < 0 || x + dx >= w || y + dy >= h || z + dz >= d) continue;
        const next = at + dx + dy * w + dz * w * h;
        if (this.filled[next] && !shell[next]) { this.filled[next] = 0; open.push(next); }
      }
    }
  }

  at(spot) {
    const [x, y, z] = spot.map((v, i) => Math.min(this.size[i] - 1, Math.max(0, Math.floor((v - this.low[i]) / this.cell))));
    return x + this.size[0] * (y + this.size[1] * z);
  }

  middle(x, y) {
    const spot = (z) => [x, y, this.low[2] + (z + 0.5) * this.cell];
    let best = null;
    for (let ring = 0; ring <= 6 && !best; ring++) {
      for (const dx of ring ? [-ring, ring] : [0]) {
        let from = -1;
        for (let z = 0; z < this.size[2]; z++) {
          const inside = this.filled[this.at([x + dx * this.cell, y, spot(z)[2]])];
          if (inside && from < 0) from = z;
          if (!inside && from >= 0) {
            if (!best || z - from > best[1] - best[0]) best = [from, z];
            from = -1;
          }
        }
      }
    }
    if (!best) throw new Error('no body at ' + x + ', ' + y);
    return this.low[2] + ((best[0] + best[1]) / 2) * this.cell;
  }

  distances(from, to, across = 0) {
    const far = new Int32Array(this.filled.length).fill(-1);
    const best = new Int32Array(this.filled.length).fill(0x7fffffff);
    const rings = Array.from({ length: 32 }, () => []);
    let waiting = 0;
    const offer = (at, cost) => { if (cost < best[at]) { best[at] = cost; rings[cost % 32].push(at); waiting++; } };
    const steps = Math.max(1, Math.ceil(apart(from, to) / (this.cell * 0.5)));
    for (let i = 0; i <= steps; i++) {
      const [x, y, z] = between(from, to, i / steps);
      for (const side of [1, -1]) {
        for (let off = 0; off <= across; off += this.cell * 0.5) {
          const at = this.at([x + side * off, y, z]);
          if (!this.filled[at]) break;
          offer(at, 0);
        }
      }
    }
    for (let cost = 0; waiting > 0; cost++) {
      const ring = rings[cost % 32];
      waiting -= ring.length;
      for (const at of ring) {
        if (far[at] >= 0) continue;
        far[at] = cost;
        for (const [step, length] of this.steps) if (this.filled[at + step] && far[at + step] < 0) offer(at + step, cost + length);
      }
      ring.length = 0;
    }
    return far;
  }
}

function boundsOf(positions) {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  positions.forEach((v, i) => { min[i % 3] = Math.min(min[i % 3], v); max[i % 3] = Math.max(max[i % 3], v); });
  return { min, max };
}

function cutStand(glb, primitive, positions, triangles, top) {
  const spot = (i) => Array.from(positions.subarray(i * 3, i * 3 + 3));
  const kept = new Set();
  for (let t = 0; t < triangles.length; t += 3) {
    const own = [0, 1, 2].map((k) => triangles[t + k]);
    if (own.some((i) => positions[i * 3 + 1] > top)) own.forEach((i) => kept.add(i));
    else triangles.fill(own[0], t, t + 3);
  }
  const soles = [...kept].filter((i) => positions[i * 3 + 1] < top * 2);
  for (let i = 0; i < positions.length / 3; i++) {
    if (kept.has(i)) continue;
    const near = soles.reduce((best, sole) => (apart(spot(sole), spot(i)) < apart(spot(best), spot(i)) ? sole : best));
    positions.set(spot(near), i * 3);
  }
  for (const i of kept) positions[i * 3 + 1] = Math.max(top, positions[i * 3 + 1]) - top;
  for (let i = 0; i < positions.length / 3; i++) if (!kept.has(i)) positions[i * 3 + 1] = Math.max(0, positions[i * 3 + 1]);
  overwritePositions(glb, primitive, positions);
  overwrite(glb, primitive.indices, 'SCALAR', glb.gltf.accessors[primitive.indices].componentType, triangles);
}

function overwritePositions(glb, primitive, positions) {
  overwrite(glb, primitive.attributes.POSITION, 'VEC3', 5126, positions);
  Object.assign(glb.gltf.accessors[primitive.attributes.POSITION], boundsOf(positions));
}

function grounded(marks) {
  const drop = marks.stand || 0;
  const lower = (value) => (Array.isArray(value) ? [value[0], value[1] - drop, ...value.slice(2)] : value);
  return Object.fromEntries(Object.entries(marks).map(([name, value]) => [name, name === 'worn' ? value : lower(value)]));
}

function jointSpots(marks, solid, positions) {
  const deep = ([x, y, z]) => [x, y, z ?? solid.middle(x, y)];
  const spots = { Hips: deep(marks.hips), Neck: deep(marks.neck) };
  const top = solid.low[1] + solid.size[1] * solid.cell;
  for (const [name, share] of Object.entries(SPINE_SHARES)) spots[name] = between(spots.Hips, spots.Neck, share);
  spots.Head = [...marks.head, spots.Neck[2]];
  spots.Head_end = [marks.head[0], Math.max(top - 4 * solid.cell, spots.Head[1] + 4 * solid.cell), spots.Head[2]];
  for (const [side, sign] of [['Left', 1], ['Right', -1]]) {
    const mark = (name) => (sign < 0 && marks.right ? marks.right[name] : [marks[name][0] * sign, ...marks[name].slice(1)]);
    if (marks.shoulder) {
      for (const [bone, name] of [['Arm', 'shoulder'], ['ForeArm', 'elbow'], ['Hand', 'wrist'], ['Hand_end', 'fingers']]) spots[side + bone] = deep(mark(name));
    } else {
      const reach = spots.Neck[1] - spots.Hips[1];
      for (const [k, bone] of ['Arm', 'ForeArm', 'Hand', 'Hand_end'].entries()) spots[side + bone] = [spots.Neck[0] + sign * reach * (0.5 + k * 0.4), spots.Spine2[1], spots.Neck[2]];
    }
    const arm = spots[side + 'Arm'];
    spots[side + 'Shoulder'] = [between(spots.Neck, arm, COLLAR_SHARE)[0], between(spots.Neck, arm, 0.8)[1], between(spots.Neck, arm, COLLAR_SHARE)[2]];
    for (const [bone, name] of [['UpLeg', 'hip'], ['Leg', 'knee'], ['Foot', 'ankle']]) spots[side + bone] = deep(mark(name));
    const ankle = spots[side + 'Foot'];
    const sole = [];
    for (let i = 0; i < positions.length; i += 3) if (positions[i + 1] < ankle[1] && Math.sign(positions[i] - spots.Hips[0]) === sign && Math.abs(positions[i] - ankle[0]) < ankle[1] * 2 && positions[i + 2] > ankle[2]) sole.push([positions[i], positions[i + 1], positions[i + 2]]);
    if (sole.length === 0) throw new Error('no ' + side + ' foot under the ankle');
    const tip = sole.reduce((most, spot) => Math.max(most, spot[2]), -Infinity);
    const ball = ankle[2] + (tip - ankle[2]) * TOE_SHARE;
    const front = sole.filter((spot) => spot[2] > ball);
    const across = front.reduce((sum, spot) => sum + spot[0], 0) / front.length;
    spots[side + 'ToeBase'] = [between(ankle, [across], TOE_SHARE)[0], ankle[1] * 0.3, ball];
    spots[side + 'ToeBase_end'] = [across, ankle[1] * 0.3, tip - solid.cell];
  }
  return spots;
}

function offPath(at, path) {
  return path.slice(1).reduce((least, to, k) => {
    const along = minus(to, path[k]);
    const share = Math.min(1, Math.max(0, minus(at, path[k]).reduce((sum, v, i) => sum + v * along[i], 0) / along.reduce((sum, v) => sum + v * v, 0)));
    return Math.min(least, apart(at, between(path[k], to, share)));
  }, Infinity);
}

function boneWeights(solid, positions, triangles, spots, names, height, marks) {
  const armless = !marks.shoulder;
  const bones = Object.entries(NEXT).filter(([bone]) => names.includes(bone) && !(armless && /Arm|Hand|Shoulder/.test(bone)));
  const shoulders = Math.abs(spots.LeftArm[0] - spots.RightArm[0]) / 2;
  const count = positions.length / 3;
  const cells = Array.from({ length: count }, (_, i) => solid.at(Array.from(positions.subarray(i * 3, i * 3 + 3))));
  const far = bones.map(([bone, next]) => { const field = solid.distances(spots[bone], spots[next], armless ? 0 : (TRUNK[bone] || 0) * shoulders); return cells.map((cell) => field[cell]); });
  const width = (height * BLEND_SHARE * 10) / solid.cell;
  const rows = new Float64Array(count * bones.length);
  const lost = [];
  for (let i = 0; i < count; i++) {
    const near = far.reduce((least, field) => (field[i] < 0 ? least : Math.min(least, field[i])), Infinity);
    if (near === Infinity) lost.push(i);
    else far.forEach((field, b) => { rows[i * bones.length + b] = field[i] < 0 ? 0 : Math.exp((near - field[i]) / width); });
  }
  const spot = (i) => Array.from(positions.subarray(i * 3, i * 3 + 3));
  const reached = lost.length > 0 ? Array.from({ length: count }, (_, i) => i).filter((i) => rows.subarray(i * bones.length, (i + 1) * bones.length).some((v) => v > 0)) : [];
  for (const i of lost) {
    const near = reached.reduce((best, other) => (apart(spot(other), spot(i)) < apart(spot(best), spot(i)) ? other : best));
    rows.copyWithin(i * bones.length, near * bones.length, (near + 1) * bones.length);
  }
  const tie = new Uint8Array(count);
  const slides = new Map();
  for (let i = 0; i < count; i++) {
    const at = spot(i);
    const row = rows.subarray(i * bones.length, (i + 1) * bones.length);
    const worn = (marks.worn || []).find(({ path, radius }) => offPath(at, path) <= radius);
    if (worn) {
      tie[i] = worn.cut ? CUT : HELD;
      if (worn.slide) slides.set(i, worn.slide);
      row.fill(0);
      row[bones.findIndex(([bone]) => bone === worn.bone)] = 1;
      continue;
    }
    const share = marks.loose ? 0 : Math.min(1, Math.max(0, (at[1] - marks.head[1] - CHIN[0] * height) / ((CHIN[1] - CHIN[0]) * height)));
    if (share === 0) continue;
    const sum = row.reduce((total, v) => total + v, 0);
    bones.forEach(([bone], b) => { row[b] = (row[b] / sum) * (HEADLESS.test(bone) ? 1 - share : 1) + (bone === 'Head' ? share : 0); });
  }
  const welded = new Map();
  const point = Array.from({ length: count }, (_, i) => { const key = spot(i).map((v) => Math.round(v * 1e5)).join(); if (!welded.has(key)) welded.set(key, welded.size); return welded.get(key); });
  const links = Array.from({ length: welded.size }, () => new Set());
  for (let t = 0; t < triangles.length; t += 3) for (const [a, b] of [[0, 1], [1, 2], [2, 0]]) { const [p, q] = [point[triangles[t + a]], point[triangles[t + b]]]; if (p !== q && !severed(tie[triangles[t + a]], tie[triangles[t + b]])) { links[p].add(q); links[q].add(p); } }
  let smooth = new Float64Array(welded.size * bones.length);
  point.forEach((p, i) => { const row = rows.subarray(i * bones.length, (i + 1) * bones.length); const sum = row.reduce((total, v) => total + v, 0); row.forEach((v, b) => { smooth[p * bones.length + b] = v / sum; }); });
  for (let pass = 0; pass < SMOOTHINGS; pass++) {
    const next = Float64Array.from(smooth);
    links.forEach((near, p) => { if (near.size > 0) for (let b = 0; b < bones.length; b++) { let sum = 0; for (const q of near) sum += smooth[q * bones.length + b]; next[p * bones.length + b] = (smooth[p * bones.length + b] + sum / near.size) / 2; } });
    smooth = next;
  }
  const joints = new Uint16Array(count * 4);
  const weights = new Float32Array(count * 4);
  for (let i = 0; i < count; i++) {
    const row = smooth.subarray(point[i] * bones.length, (point[i] + 1) * bones.length);
    const best = Array.from(row, (w, b) => [w, b]).sort((a, b) => b[0] - a[0]).slice(0, 4).filter(([w], k) => k === 0 || w >= SMALLEST_WEIGHT);
    const sum = best.reduce((total, [w]) => total + w, 0);
    best.forEach(([w, b], k) => { joints[i * 4 + k] = names.indexOf(bones[b][0]); weights[i * 4 + k] = w / sum; });
  }
  return { joints, weights, tie, slides };
}

function cutLoose(triangles, tie) {
  for (let t = 0; t < triangles.length; t += 3) {
    const [a, b, c] = [0, 1, 2].map((k) => tie[triangles[t + k]]);
    if (severed(a, b) || severed(b, c) || severed(c, a)) triangles.fill(triangles[t], t, t + 3);
  }
}

function arc(from, to) {
  const [a, b] = [unit(from), unit(to)];
  const dot = a.reduce((sum, v, i) => sum + v * b[i], 0);
  if (dot < -0.9999) throw new Error('a bone points against its pattern');
  return unit([a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], 1 + dot]);
}

function raisedArms(spots) {
  const raised = { ...spots };
  const swings = new Map();
  for (const [side, sign] of [['Left', 1], ['Right', -1]]) {
    for (const [bone, next] of [['Arm', 'ForeArm'], ['ForeArm', 'Hand'], ['Hand', 'Hand_end']]) {
      const along = minus(spots[side + next], spots[side + bone]);
      const out = unit([sign, -ARM_DROOP, 0]).map((v) => v * Math.hypot(...along));
      swings.set(side + bone, arc(along, out));
      raised[side + next] = raised[side + bone].map((v, i) => v + out[i]);
    }
    swings.set(side + 'Hand_end', swings.get(side + 'Hand'));
  }
  return { raised, swings };
}

function repose(glb, primitive, positions, { joints, weights }, moves) {
  const normals = values(glb, primitive.attributes.NORMAL);
  const turned = (m, at) => [0, 1, 2].map((r) => m[r] * at[0] + m[4 + r] * at[1] + m[8 + r] * at[2]);
  for (let i = 0; i < positions.length / 3; i++) {
    const [at, normal] = [positions, normals].map((list) => Array.from(list.subarray(i * 3, i * 3 + 3)));
    const [to, facing] = [[0, 0, 0], [0, 0, 0]];
    for (let k = 0; k < 4; k++) {
      const share = weights[i * 4 + k];
      const move = moves[joints[i * 4 + k]];
      const [spot, way] = [move ? moved(move, at) : at, move ? turned(move, normal) : normal];
      for (let c = 0; c < 3; c++) { to[c] += share * spot[c]; facing[c] += share * way[c]; }
    }
    positions.set(to, i * 3);
    normals.set(unit(facing), i * 3);
  }
  overwrite(glb, primitive.attributes.NORMAL, 'VEC3', 5126, normals);
  overwritePositions(glb, primitive, positions);
}

export function rigged(source, authored) {
  const glb = { gltf: structuredClone(source.gltf), bin: Buffer.from(source.bin) };
  const { gltf } = glb;
  const skin = gltf.skins[0];
  const names = skin.joints.map((joint) => gltf.nodes[joint].name);
  const primitives = gltf.nodes.filter((node) => node.mesh !== undefined).flatMap((node) => gltf.meshes[node.mesh].primitives);
  if (gltf.skins.length !== 1 || primitives.length !== 1) throw new Error('a hero has one skin and one primitive');
  const [primitive] = primitives;
  const positions = values(glb, primitive.attributes.POSITION);
  const triangles = values(glb, primitive.indices);
  const drawn = boundsOf(positions);
  if (authored.stand) cutStand(glb, primitive, positions, triangles, authored.stand);
  const { min: low, max: high } = boundsOf(positions);
  gltf.asset.extras = { ...gltf.asset.extras, fit: { min: [drawn.min[0], low[1], drawn.min[2]], max: [drawn.max[0], high[1], drawn.max[2]] } };
  const solid = new Solid(positions, triangles, low, high);
  const marks = grounded(authored);
  const spots = { root: [0, 0, 0], ...jointSpots(marks, solid, positions) };
  const skinning = boneWeights(solid, positions, triangles, spots, names, high[1] - low[1], marks);
  for (const [i, slide] of skinning.slides) slide.forEach((v, c) => { positions[i * 3 + c] += v; });
  if (skinning.tie.includes(CUT)) {
    cutLoose(triangles, skinning.tie);
    overwrite(glb, primitive.indices, 'SCALAR', gltf.accessors[primitive.indices].componentType, triangles);
  }
  const { raised, swings } = marks.shoulder ? raisedArms(spots) : { raised: spots, swings: new Map() };
  repose(glb, primitive, positions, skinning, names.map((name) => swings.has(name) && multiply(placedAt(raised[name], swings.get(name), [1, 1, 1]), placedAt(minus([0, 0, 0], spots[name]), [0, 0, 0, 1], [1, 1, 1]))));
  const { parents } = worldsOf(gltf);
  const nodeOf = new Map(names.map((name, k) => [name, skin.joints[k]]));
  const pattern = new Map();
  const patternTurn = (at) => { if (at < 0) return [0, 0, 0, 1]; if (!pattern.has(at)) pattern.set(at, unit(turnBy(patternTurn(parents[at]), gltf.nodes[at].rotation || [0, 0, 0, 1]))); return pattern.get(at); };
  const { worlds } = worldsOf(gltf);
  const turns = new Map([['root', [0, 0, 0, 1]]]);
  const locals = new Map();
  for (const [k, name] of names.entries()) {
    const at = skin.joints[k];
    if (name === 'root') { locals.set(at, { translation: [0, 0, 0], rotation: [0, 0, 0, 1], scale: [FULL_SCALE, FULL_SCALE, FULL_SCALE] }); continue; }
    const parent = gltf.nodes[parents[at]].name;
    const next = NEXT[name];
    const turn = next ? unit(turnBy(arc(minus(worlds[nodeOf.get(next)].slice(12, 15), worlds[at].slice(12, 15)), minus(raised[next], raised[name])), patternTurn(at))) : turns.get(parent);
    turns.set(name, turn);
    const above = placedAt(raised[parent], turns.get(parent), [FULL_SCALE, FULL_SCALE, FULL_SCALE]);
    locals.set(at, { translation: moved(inverted(above), raised[name]), rotation: unit(turnBy(unturned(turns.get(parent)), turn)), scale: [1, 1, 1] });
  }
  for (const [at, local] of locals) { delete gltf.nodes[at].matrix; Object.assign(gltf.nodes[at], local); }
  const rest = worldsOf(gltf).worlds;
  overwrite(glb, skin.inverseBindMatrices, 'MAT4', 5126, skin.joints.flatMap((joint) => inverted(rest[joint])));
  overwrite(glb, primitive.attributes.JOINTS_0, 'VEC4', 5123, skinning.joints);
  overwrite(glb, primitive.attributes.WEIGHTS_0, 'VEC4', 5126, skinning.weights);
  return glb;
}
