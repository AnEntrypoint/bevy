import test from "node:test";
import assert from "node:assert/strict";
import { throughTriangle } from "./index.mjs";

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
