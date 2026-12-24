const RAD = Math.PI / 180, DEG = 180 / Math.PI;

export function eulerToQuat(yaw, pitch, roll, out, o = 0) {
  const y = yaw * RAD / 2, x = pitch * RAD / 2, z = roll * RAD / 2;
  const sy = Math.sin(y), cy = Math.cos(y), sx = Math.sin(x), cx = Math.cos(x), sz = Math.sin(z), cz = Math.cos(z);
  out[o] = cy * sx * cz + sy * cx * sz;
  out[o + 1] = sy * cx * cz - cy * sx * sz;
  out[o + 2] = cy * cx * sz - sy * sx * cz;
  out[o + 3] = cy * cx * cz + sy * sx * sz;
  return out;
}

export function quatToEuler(x, y, z, w) {
  const s = Math.max(-1, Math.min(1, 2 * (w * x - y * z)));
  const pitch = Math.asin(s);
  if (Math.abs(s) > 0.9999999) return { yaw: Math.atan2(-2 * (x * z - w * y), 1 - 2 * (y * y + z * z)) * DEG, pitch: pitch * DEG, roll: 0 };
  return {
    yaw: Math.atan2(2 * (x * z + w * y), 1 - 2 * (x * x + y * y)) * DEG,
    pitch: pitch * DEG,
    roll: Math.atan2(2 * (x * y + w * z), 1 - 2 * (x * x + z * z)) * DEG,
  };
}

export function turned(q, o, x, y, z, out, p = 0) {
  const qx = q[o], qy = q[o + 1], qz = q[o + 2], qw = q[o + 3];
  const tx = 2 * (qy * z - qz * y), ty = 2 * (qz * x - qx * z), tz = 2 * (qx * y - qy * x);
  out[p] = x + qw * tx + qy * tz - qz * ty;
  out[p + 1] = y + qw * ty + qz * tx - qx * tz;
  out[p + 2] = z + qw * tz + qx * ty - qy * tx;
  return out;
}

export function unturned(q, o, x, y, z, out, p = 0) {
  const qx = -q[o], qy = -q[o + 1], qz = -q[o + 2], qw = q[o + 3];
  const tx = 2 * (qy * z - qz * y), ty = 2 * (qz * x - qx * z), tz = 2 * (qx * y - qy * x);
  out[p] = x + qw * tx + qy * tz - qz * ty;
  out[p + 1] = y + qw * ty + qz * tx - qx * tz;
  out[p + 2] = z + qw * tz + qx * ty - qy * tx;
  return out;
}

export function multiplied(a, i, b, j, out, o) {
  const ax = a[i], ay = a[i + 1], az = a[i + 2], aw = a[i + 3], bx = b[j], by = b[j + 1], bz = b[j + 2], bw = b[j + 3];
  out[o] = aw * bx + ax * bw + ay * bz - az * by;
  out[o + 1] = aw * by - ax * bz + ay * bw + az * bx;
  out[o + 2] = aw * bz + ax * by - ay * bx + az * bw;
  out[o + 3] = aw * bw - ax * bx - ay * by - az * bz;
  return out;
}

export function blended(a, i, b, j, t, out, o) {
  const dot = a[i] * b[j] + a[i + 1] * b[j + 1] + a[i + 2] * b[j + 2] + a[i + 3] * b[j + 3];
  const s = dot < 0 ? -t : t, r = 1 - t;
  const x = a[i] * r + b[j] * s, y = a[i + 1] * r + b[j + 1] * s, z = a[i + 2] * r + b[j + 2] * s, w = a[i + 3] * r + b[j + 3] * s;
  const n = 1 / (Math.hypot(x, y, z, w) || 1);
  out[o] = x * n; out[o + 1] = y * n; out[o + 2] = z * n; out[o + 3] = w * n;
  return out;
}
