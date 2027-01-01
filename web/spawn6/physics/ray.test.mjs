import test from "node:test";
import assert from "node:assert/strict";
import { throughTriangle, nearestFace } from "./index.mjs";

test("a ray meets a triangle where its plane and its edges say, from either side", () => {
  let seed = 9; const roll = () => ((seed = (seed * 16807) % 2147483647) / 2147483647) * 4 - 2;
  let hits = 0;
  for (let n = 0; n < 5000; n++) {
    const p = Array.from({ length: 9 }, roll), from = [roll(), roll(), 5], way = [roll() * 0.2, roll() * 0.2, -1], t = throughTriangle(p, 0, 3, 6, from, way, 20);
    const at = [0, 1].map((k) => p.slice(0, 3).map((v, i) => p[3 * k + 3 + i] - v)), normal = [at[0][1] * at[1][2] - at[0][2] * at[1][1], at[0][2] * at[1][0] - at[0][0] * at[1][2], at[0][0] * at[1][1] - at[0][1] * at[1][0]], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const want = dot(normal, p.slice(0, 3).map((v, i) => v - from[i])) / dot(normal, way), spot = from.map((v, i) => v + way[i] * want);
    const sides = [0, 3, 6].map((a, k) => { const b = [3, 6, 0][k], e = [0, 1, 2].map((i) => p[b + i] - p[a + i]), to = [0, 1, 2].map((i) => spot[i] - p[a + i]); return dot(normal, [e[1] * to[2] - e[2] * to[1], e[2] * to[0] - e[0] * to[2], e[0] * to[1] - e[1] * to[0]]); }), least = Math.min(...sides);
    if (Math.abs(least) < 1e-6 || Math.abs(dot(normal, way)) < 1e-6) continue;
    if (least > 0 && want >= 0 && want <= 20) { hits++; assert.ok(Math.abs(t - want) < 1e-6 * Math.max(1, want)); } else assert.equal(t, -1);
  }
  assert.ok(hits > 200);
});

const everyFace = ({ positions: p, indices }, from, way, most) => {
  const total = indices ? indices.length / 3 : p.length / 9, at = (i) => (indices ? indices[i] : i) * 3;
  let distance = most, face = -1;
  for (let i = 0; i < total; i++) { const t = throughTriangle(p, at(i * 3), at(i * 3 + 1), at(i * 3 + 2), from, way, distance); if (t >= 0) { distance = t; face = i; } }
  return { face, distance };
};

test("a ray against a boxed mesh answers exactly as a ray against every triangle", () => {
  let seed = 77; const unit = () => (seed = (seed * 16807) % 2147483647) / 2147483647, roll = (wide) => (unit() - 0.5) * wide;
  const grid = (wide, deep, height, shift) => {
    const positions = [], indices = [];
    for (let z = 0; z <= deep; z++) for (let x = 0; x <= wide; x++) positions.push(x + shift, height(), z + shift);
    for (let z = 0; z < deep; z++) for (let x = 0; x < wide; x++) { const a = z * (wide + 1) + x, b = a + wide + 1; indices.push(a, b, a + 1, a + 1, b, b + 1); }
    return { positions: Float32Array.from(positions), indices: Uint32Array.from(indices), version: 1 };
  };
  const soup = { positions: Float32Array.from({ length: 9 * 500 }, (_, i) => Math.floor(i / 9) % 25 + roll(3)), version: 1 };
  const meshes = [grid(20, 20, () => 0, 0), grid(23, 17, () => roll(4), 0), grid(16, 16, () => roll(0.01), 5000), soup];
  let hits = 0;
  for (const mesh of meshes) {
    const p = mesh.positions, corner = () => { const v = 3 * Math.floor(unit() * (p.length / 3)); return [p[v], p[v + 1], p[v + 2]]; };
    for (let n = 0; n < 4000; n++) {
      const aim = corner(), from = [aim[0] + roll(30), aim[1] + roll(30), aim[2] + roll(30)];
      let way = [0, 1, 2].map((k) => aim[k] - from[k] + (n % 2 ? roll(2) : 0));
      if (n % 5 === 0) { from[0] = aim[0]; from[2] = aim[2]; way = [0, aim[1] > from[1] ? 1 : -1, 0]; }
      if (n % 7 === 0) { from[1] = aim[1]; way = [1, 0, 0]; from[0] = aim[0] - 40; from[2] = aim[2]; }
      const most = n % 3 ? 1e6 : unit() * 2, want = everyFace(mesh, from, way, most);
      assert.deepEqual(nearestFace(mesh, from, way, most), want);
      if (want.face >= 0) hits++;
    }
  }
  assert.ok(hits > 3000, hits + " hits");
});

test("a mesh without a version is read as it stands, and a new mesh gets its own boxes", () => {
  const flat = (height) => Float32Array.from({ length: 9 * 300 }, (_, i) => [0, height, 0, 1, height, 0, 0, height, 1][i % 9]);
  const moving = { positions: flat(0) }, from = [0.2, 10, 0.2], down = [0, -1, 0];
  assert.equal(nearestFace(moving, from, down, 100).distance, 10);
  moving.positions.set(flat(5));
  assert.equal(nearestFace(moving, from, down, 100).distance, 5);
  assert.equal(nearestFace({ positions: flat(2), version: 1 }, from, down, 100).distance, 8);
  assert.equal(nearestFace({ positions: flat(3), version: 1 }, from, down, 100).distance, 7);
});
