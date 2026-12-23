import { engine } from "spawn/core/engine.mjs";
import { BOX, KINEMATIC, MS, PS, S, SINK, STATIC } from "./core.library.js";
import { own } from "./share.js";
import { BODY, HEAD, JOINT, MANIFOLD, NUMBERS, POINT, VERSION } from "./layout.js";
import { keepsOut, rests } from "./rest.js";

export * from "./core.library.js";

const NO_JOINTS = { m: 0 };
let blows = new Float64Array(512), room = new Float64Array(0), seat = new Int32Array(0), seated = new Int32Array(0), turn = 0, who = new Int32Array(0), n = 0;

function roomFor(numbers) {
  const at = engine.physics_room(numbers), buffer = engine.memory.buffer;
  if (room.buffer !== buffer || room.byteOffset !== at || room.length !== numbers) room = new Float64Array(buffer, at, numbers);
  return room;
}

function sits(i) {
  if (seated[i] === turn) return seat[i];
  if (n === who.length) { const more = new Int32Array(Math.max(256, n * 2)); more.set(who); who = more; }
  seated[i] = turn; who[n] = i;
  return (seat[i] = n++);
}

function seats(joints) {
  if (seat.length < S.cap) { seat = new Int32Array(S.cap); seated = new Int32Array(S.cap); turn = 0; }
  turn = (turn + 1) | 0; n = 0;
  for (let k = 0; k < S.nall; k++) sits(S.all[k]);
  for (let m = 0; m < S.nm; m++) { sits(S.mA[m]); sits(S.mB[m]); }
  for (let k = 0; k < joints.m; k++) { const j = joints.list[k]; sits(joints.a[j]); sits(joints.b[j]); }
}

function laysBodies(out) {
  const { x, q, v, w, im, ii, damp, push, tv, bear, surf, roll, fr, re, kind, lock, shape, pushed, belts } = S;
  for (let k = 0, o = HEAD; k < n; k++, o += BODY) {
    const i = who[k], i3 = i * 3, i4 = i * 4, i6 = i * 6;
    out[o] = x[i3]; out[o + 1] = x[i3 + 1]; out[o + 2] = x[i3 + 2];
    out[o + 3] = q[i4]; out[o + 4] = q[i4 + 1]; out[o + 5] = q[i4 + 2]; out[o + 6] = q[i4 + 3];
    out[o + 7] = v[i3]; out[o + 8] = v[i3 + 1]; out[o + 9] = v[i3 + 2];
    out[o + 10] = w[i3]; out[o + 11] = w[i3 + 1]; out[o + 12] = w[i3 + 2];
    out[o + 13] = im[i];
    for (let c = 0; c < 6; c++) { out[o + 14 + c] = ii[i6 + c]; out[o + 22 + c] = pushed ? push[i6 + c] : 0; out[o + 28 + c] = tv[i6 + c]; }
    out[o + 20] = damp[i * 2]; out[o + 21] = damp[i * 2 + 1];
    out[o + 34] = bear[i];
    out[o + 35] = belts ? surf[i3] : 0; out[o + 36] = belts ? surf[i3 + 1] : 0; out[o + 37] = belts ? surf[i3 + 2] : 0;
    out[o + 38] = roll[i]; out[o + 39] = fr[i]; out[o + 40] = re[i];
    out[o + 41] = kind[i]; out[o + 42] = lock[i]; out[o + 43] = shape[i] < BOX ? 1 : 0;
  }
}

function laysBlows() {
  const { mA, mB, mN, mF, pF, nm, x, v, w } = S;
  if (blows.length < nm * 2) blows = new Float64Array(Math.max(nm * 2, blows.length * 2));
  S.mH = blows;
  for (let m = 0; m < nm; m++) {
    const f = m * MS, a = mA[m] * 3, b = mB[m] * 3, nx = mF[f], ny = mF[f + 1], nz = mF[f + 2];
    const comes = nx * (v[a] - v[b]) + ny * (v[a + 1] - v[b + 1]) + nz * (v[a + 2] - v[b + 2]);
    let onA = 0, onB = 0;
    for (let k = 0, u = m * 4 * PS + 18; k < mN[m]; k++, u += PS) {
      const ax = pF[u] - x[a], ay = pF[u + 1] - x[a + 1], az = pF[u + 2] - x[a + 2], bx = pF[u] - x[b], by = pF[u + 1] - x[b + 1], bz = pF[u + 2] - x[b + 2];
      onA = Math.max(onA, comes - w[b] * (by * nz - bz * ny) - w[b + 1] * (bz * nx - bx * nz) - w[b + 2] * (bx * ny - by * nx));
      onB = Math.max(onB, comes + w[a] * (ay * nz - az * ny) + w[a + 1] * (az * nx - ax * nz) + w[a + 2] * (ax * ny - ay * nx));
    }
    blows[m * 2] = onA; blows[m * 2 + 1] = onB;
  }
}

function laysManifolds(out, at) {
  const { mA, mB, mN, mF, pF, nm } = S;
  for (let m = 0, o = at; m < nm; m++, o += MANIFOLD) {
    const f = m * MS;
    out[o] = seat[mA[m]]; out[o + 1] = seat[mB[m]]; out[o + 2] = mN[m];
    out[o + 3] = mF[f]; out[o + 4] = mF[f + 1]; out[o + 5] = mF[f + 2];
    out[o + 6] = mF[f + 11]; out[o + 7] = mF[f + 12]; out[o + 8] = mF[f + 13]; out[o + 9] = mF[f + 14];
    for (let k = 0, p = o + 12, u = m * 4 * PS; k < mN[m]; k++, p += POINT, u += PS) {
      out[p] = pF[u + 18]; out[p + 1] = pF[u + 19]; out[p + 2] = pF[u + 20]; out[p + 3] = pF[u + 12]; out[p + 4] = pF[u + 14];
    }
  }
}

function laysJoints(out, at, joints) {
  for (let k = 0, o = at; k < joints.m; k++, o += JOINT) {
    const j = joints.list[k], f = j * NUMBERS;
    out[o] = seat[joints.a[j]]; out[o + 1] = seat[joints.b[j]]; out[o + 2] = joints.kind[j]; out[o + 3] = joints.on[j];
    for (let c = 0; c < NUMBERS; c++) out[o + 4 + c] = joints.f[f + c];
  }
}

function takesBodies(from) {
  const { x, q, v, w, dp, da, kind } = S;
  for (let k = 0, o = HEAD; k < n; k++, o += BODY) {
    const i = who[k], i3 = i * 3, i4 = i * 4, is = kind[i];
    if (is === STATIC) { dp[i3] = dp[i3 + 1] = dp[i3 + 2] = da[i3] = da[i3 + 1] = da[i3 + 2] = 0; continue; }
    x[i3] = from[o]; x[i3 + 1] = from[o + 1]; x[i3 + 2] = from[o + 2];
    q[i4] = from[o + 3]; q[i4 + 1] = from[o + 4]; q[i4 + 2] = from[o + 5]; q[i4 + 3] = from[o + 6];
    dp[i3] = from[o + 13]; dp[i3 + 1] = from[o + 14]; dp[i3 + 2] = from[o + 15];
    da[i3] = from[o + 16]; da[i3 + 1] = from[o + 17]; da[i3 + 2] = from[o + 18];
    if (is === KINEMATIC) continue;
    v[i3] = from[o + 7]; v[i3 + 1] = from[o + 8]; v[i3 + 2] = from[o + 9];
    w[i3] = from[o + 10]; w[i3 + 1] = from[o + 11]; w[i3 + 2] = from[o + 12];
  }
}

function takesManifolds(from, at) {
  const { mN, mF, pF, nm } = S;
  for (let m = 0, o = at; m < nm; m++, o += MANIFOLD) {
    const f = m * MS, nx = mF[f], ny = mF[f + 1], nz = mF[f + 2], side = nx * nx > 0.33;
    const p = side ? nx : nz, l = 1 / Math.sqrt(ny * ny + p * p), tx = side ? ny * l : 0, ty = side ? -p * l : p * l, tz = side ? 0 : -ny * l;
    const sx = ny * tz - nz * ty, sy = nz * tx - nx * tz, sz = nx * ty - ny * tx, px = from[o + 6], py = from[o + 7], pz = from[o + 8];
    mF[f + 3] = tx; mF[f + 4] = ty; mF[f + 5] = tz; mF[f + 6] = sx; mF[f + 7] = sy; mF[f + 8] = sz;
    mF[f + 11] = px * tx + py * ty + pz * tz; mF[f + 12] = px * sx + py * sy + pz * sz; mF[f + 13] = from[o + 9]; mF[f + 14] = 0;
    for (let k = 0, r = o + 12, u = m * 4 * PS; k < mN[m]; k++, r += POINT, u += PS) { pF[u + 15] = from[r]; pF[u + 14] = from[r + 4]; pF[u + 16] = from[r + 5]; }
  }
}

function takesJoints(from, at, joints) {
  for (let k = 0, o = at; k < joints.m; k++, o += JOINT) {
    const j = joints.list[k], f = j * NUMBERS;
    joints.on[j] = from[o + 3];
    for (let c = 30; c < NUMBERS; c++) joints.f[f + c] = from[o + 4 + c];
  }
}

export function solve(dt, parts) {
  const joints = S.jointed ?? NO_JOINTS;
  seats(joints);
  const manifolds = HEAD + n * BODY, jointsAt = manifolds + S.nm * MANIFOLD, numbers = jointsAt + joints.m * JOINT, all = roomFor(numbers);
  all[0] = VERSION; all[1] = n; all[2] = S.nm; all[3] = joints.m; all[4] = dt; all[5] = parts;
  all[6] = S.g[0]; all[7] = S.g[1]; all[8] = S.g[2]; all[9] = own.rest.bounce; all[10] = SINK;
  laysBlows(); laysBodies(all); laysManifolds(all, manifolds); laysJoints(all, jointsAt, joints);
  if (!engine.physics_solve()) throw new Error("lib/physics/core.js: the solver refused a step of " + n + " bodies, " + S.nm + " touches and " + joints.m + " joints");
  const now = roomFor(numbers);
  takesBodies(now); takesManifolds(now, manifolds); takesJoints(now, jointsAt, joints);
  keepsOut();
  S.moved = (S.moved + 1) | 0;
  rests(dt);
}
