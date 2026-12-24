import { eulerToQuat, quatToEuler, turned } from "../world/turn.mjs";

const RAD = Math.PI / 180;
const X = (v) => v.x ?? v[0] ?? 0, Y = (v) => v.y ?? v[1] ?? 0, Z = (v) => v.z ?? v[2] ?? 0;
const vec = (x, y, z) => ({ x, y, z });

export const add = (a, b) => vec(X(a) + X(b), Y(a) + Y(b), Z(a) + Z(b));
export const sub = (a, b) => vec(X(a) - X(b), Y(a) - Y(b), Z(a) - Z(b));
export const scale = (v, s) => vec(X(v) * s, Y(v) * s, Z(v) * s);
export const dot = (a, b) => X(a) * X(b) + Y(a) * Y(b) + Z(a) * Z(b);
export const length = (v) => Math.hypot(X(v), Y(v), Z(v));
export const distance = (a, b) => Math.hypot(X(a) - X(b), Y(a) - Y(b), Z(a) - Z(b));
export const cross = (a, b) => vec(Y(a) * Z(b) - Z(a) * Y(b), Z(a) * X(b) - X(a) * Z(b), X(a) * Y(b) - Y(a) * X(b));

export function normalize(v) {
  const n = length(v);
  return n > 1e-12 ? scale(v, 1 / n) : vec(0, 0, 0);
}

export function directionFromYawPitch(yaw, pitch = 0) {
  const c = Math.cos(pitch * RAD);
  return vec(-Math.sin(yaw * RAD) * c, Math.sin(pitch * RAD), -Math.cos(yaw * RAD) * c);
}

export function rotationFromEuler(euler) {
  const q = typeof euler === "number" ? eulerToQuat(euler, 0, 0, [0, 0, 0, 1]) : eulerToQuat(euler?.yaw ?? 0, euler?.pitch ?? 0, euler?.roll ?? 0, [0, 0, 0, 1]);
  return { x: q[0], y: q[1], z: q[2], w: q[3] };
}

export const eulerFromRotation = (q) => quatToEuler(q.x, q.y, q.z, q.w);

export function rotate(rotation, v) {
  const q = rotation !== null && typeof rotation === "object" && rotation.w !== undefined ? rotation : rotationFromEuler(rotation);
  const out = turned([q.x, q.y, q.z, q.w], 0, X(v), Y(v), Z(v), [0, 0, 0]);
  return vec(out[0], out[1], out[2]);
}

const AXES = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1], "-x": [-1, 0, 0], "-y": [0, -1, 0], "-z": [0, 0, -1] };

export function rotationFromDirection(direction, axis = "-z") {
  const from = AXES[axis];
  if (!from) throw new Error(`rotationFromDirection: no axis ${axis}`);
  const d = normalize(direction);
  if (length(d) === 0) return { x: 0, y: 0, z: 0, w: 1 };
  if (axis === "-z" || axis === "z") {
    const s = axis === "z" ? 1 : -1, flat = Math.hypot(d.x, d.z);
    const yaw = flat < 1e-9 ? 0 : Math.atan2(s * d.x, s * d.z);
    return rotationFromEuler({ yaw: yaw / RAD, pitch: (-s * Math.atan2(d.y, flat)) / RAD });
  }
  const c = from[0] * d.x + from[1] * d.y + from[2] * d.z;
  if (c < -0.999999) return axis.endsWith("y") ? { x: 0, y: 0, z: 1, w: 0 } : { x: 0, y: 1, z: 0, w: 0 };
  const n = cross(from, d), w = 1 + c, k = 1 / Math.hypot(n.x, n.y, n.z, w);
  return { x: n.x * k, y: n.y * k, z: n.z * k, w: w * k };
}
