import { DYNAMIC, KINEMATIC, RAY, S, TRI, find, joins, rays } from "./core.library.js";
import { own } from "./share.js";

const TOLD = 4, CLEAR = 1e-3, WENT = new Float64Array(6), FROM = new Float64Array(3);

function turnsWith(L) {
  const { da } = S, x = da[L * 3], y = da[L * 3 + 1], z = da[L * 3 + 2], t = Math.sqrt(x * x + y * y + z * z);
  if (!(t > 1e-9)) return;
  const ux = x / t, uy = y / t, uz = z / t, c = Math.cos(t), s = Math.sin(t), [rx, ry, rz] = FROM, d = (ux * rx + uy * ry + uz * rz) * (1 - c);
  FROM[0] = rx * c + (uy * rz - uz * ry) * s + ux * d;
  FROM[1] = ry * c + (uz * rx - ux * rz) * s + uy * d;
  FROM[2] = rz * c + (ux * ry - uy * rx) * s + uz * d;
}

function keptFrom(i, L) {
  const { x, v, dp } = S, i3 = i * 3, l3 = L * 3, goes = S.kind[L] === KINEMATIC;
  for (let c = 0; c < 3; c++) FROM[c] = x[i3 + c] - dp[i3 + c] - x[l3 + c] + (goes ? dp[l3 + c] : 0);
  if (goes) turnsWith(L);
  const ox = x[l3] + FROM[0], oy = x[l3 + 1] + FROM[1], oz = x[l3 + 2] + FROM[2];
  const dx = x[i3] - ox, dy = x[i3 + 1] - oy, dz = x[i3 + 2] - oz, far = Math.sqrt(dx * dx + dy * dy + dz * dz);
  if (!(far > 0) || (!goes && far + CLEAR <= S.clear[i])) return;
  if (L === 0) RAY[3] = S.triRay(0, S.space[i], ox, oy, oz, dx / far, dy / far, dz / far, far, undefined, RAY);
  else rays(L, ox, oy, oz, dx / far, dy / far, dz / far, far);
  const met = RAY[3];
  if (met < 0 || (met === 0 && S.shape[L] !== TRI)) return;
  const share = Math.max(0, met - CLEAR) / far - 1, sx = dx * share, sy = dy * share, sz = dz * share;
  const closes = (v[i3] - v[l3]) * RAY[0] + (v[i3 + 1] - v[l3 + 1]) * RAY[1] + (v[i3 + 2] - v[l3 + 2]) * RAY[2];
  x[i3] += sx; x[i3 + 1] += sy; x[i3 + 2] += sz;
  dp[i3] += sx; dp[i3 + 1] += sy; dp[i3 + 2] += sz;
  if (closes < 0) for (let c = 0; c < 3; c++) v[i3 + c] -= closes * RAY[c];
}

export function keepsOut() {
  if (S.land === null) return;
  for (let k = 0; k < S.na; k++) {
    const i = S.act[k];
    if (S.kind[i] !== DYNAMIC || (S.lock[i] & TOLD) !== 0) continue;
    for (let p = S.th[i]; p !== 0; p = S.tn[p - 1]) keptFrom(i, S.pa[p - 1] + S.pb[p - 1] - i);
  }
}

function carries(i) {
  const { v, w, kind, lv } = S, i3 = i * 3;
  return lv[i] !== 0 || (kind[i] === KINEMATIC && (v[i3] !== 0 || v[i3 + 1] !== 0 || v[i3 + 2] !== 0 || w[i3] !== 0 || w[i3 + 1] !== 0 || w[i3 + 2] !== 0));
}

function islands() {
  const { act, na, kind, isl, quiet, mA, mB, nm } = S;
  for (let k = 0; k < na; k++) isl[act[k]] = act[k];
  for (let m = 0; m < nm; m++) {
    const a = mA[m], b = mB[m], both = kind[a] === DYNAMIC && kind[b] === DYNAMIC;
    if (both) { joins(a, b); continue; }
    const by = kind[a] === DYNAMIC ? b : a;
    if (carries(by)) quiet[a + b - by] = -1;
  }
  if (S.joints !== null) S.joints.joins(isl);
}

function calms(i, dt, slow, most, share) {
  const { dp, da, lv, mean, gained, quiet } = S, i3 = i * 3, i6 = i * 6, i7 = i * 7;
  WENT[0] = dp[i3] / dt; WENT[1] = dp[i3 + 1] / dt - lv[i]; WENT[2] = dp[i3 + 2] / dt;
  WENT[3] = da[i3] / dt; WENT[4] = da[i3 + 1] / dt; WENT[5] = da[i3 + 2] / dt;
  let now = 0, was = 0, goes = 0, turns = 0, gains = 0;
  for (let c = 0; c < 6; c++) { const weigh = c < 3 ? most : slow; now += WENT[c] * WENT[c] * weigh; was += mean[i6 + c] * mean[i6 + c] * weigh; }
  const follows = now < was ? 1 : share;
  for (let c = 0; c < 6; c++) {
    const g = (mean[i6 + c] += (WENT[c] - mean[i6 + c]) * follows), d = g - gained[i7 + c];
    if (c < 3) goes += g * g; else turns += g * g;
    gains += d * d * (c < 3 ? most : slow);
  }
  const under = goes < slow && turns < most ? gained[i7 + 6] + dt : 0;
  gained[i7 + 6] = under;
  const still = goes < 0.01 * slow && turns < 0.01 * most, steady = under > 0 && (still || gains < 0.01 * slow * most);
  if (!steady) for (let c = 0; c < 6; c++) gained[i7 + c] = mean[i6 + c];
  quiet[i] = Math.max(steady ? Math.max(quiet[i], 0) + dt : 0, 0.1 * under);
}

export function rests(dt) {
  const { act, na, isl, rad, quiet, rest, mean, gained } = S, { speed, turn, wait } = own.rest;
  const slow = speed * speed, share = wait > dt ? dt / wait : 1;
  for (let k = 0; k < na; k++) { const i = act[k]; calms(i, dt, slow, Math.max(turn * turn, slow / (rad[i] * rad[i])), share); }
  islands();
  for (let k = 0; k < na; k++) { const i = act[k], r = find(isl, i); if (quiet[i] < quiet[r]) quiet[r] = quiet[i]; }
  for (let k = 0; k < na; k++) { const i = act[k], r = find(isl, i); if (quiet[r] < quiet[i]) quiet[i] = quiet[r]; rest[i] = quiet[i] >= wait ? 1 : 0; }
  for (let k = 0; k < na; k++) {
    const i = act[k];
    if (rest[i] !== 1) continue;
    quiet[i] = 0; mean.fill(0, i * 6, i * 6 + 6); gained.fill(0, i * 7, i * 7 + 7);
  }
}
