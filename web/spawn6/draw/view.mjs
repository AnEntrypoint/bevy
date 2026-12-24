import { Matrix4, Vector3, Quaternion } from "./three.mjs";
import { desk } from "./desk.mjs";
import { CAMERAS, CAMERA_STRIDE } from "./gpu.mjs";

export const WIND = [1, 0, 0, 0];
const FLOATS = CAMERA_STRIDE / 4;
let slots = 1;
export class View {
  constructor() {
    this.slot = slots++; this.data = new Float32Array(FLOATS); this.view = new Matrix4(); this.projection = new Matrix4(); this.world = new Matrix4(); this.clip = new Matrix4(); this.under = new Matrix4(); this.planes = new Float32Array(20); this.eye = [0, 0, 0]; this.ahead = [0, 0, -1];
    this.place = null; this.layers = 0xffffffff; this.near = 0.1; this.far = 1000; this.wide = 1; this.high = 1; this.isFlat = false; this.detail = 1; this.small = 0; this.version = 0; this.isMain = false; this.last = new Float64Array(24);
  }
  look(position, turn, { fov = 60, near = 0.1, far = 1000, flat = false, size = 10, squeeze = 1, wide, high, shift = null }) {
    const now = [position.x, position.y, position.z, turn.x, turn.y, turn.z, turn.w, fov, near, far, flat ? 1 : 0, size, wide, high, shift?.[0] ?? 0, shift?.[1] ?? 0, squeeze], { last } = this;
    let isSame = this.version > 0;
    for (let k = 0; k < now.length; k++) if (last[k] !== now[k]) { isSame = false; last[k] = now[k]; }
    if (isSame) return false;
    this.version++;
    this.wide = wide; this.high = high; this.near = near; this.far = far; this.isFlat = flat;
    this.world.compose(position, turn, ONE); this.view.copy(this.world).invert();
    const aspect = wide / high, p = this.projection.elements;
    p.fill(0);
    if (flat) { const up = size / 2, across = up * aspect; p[0] = 1 / across; p[5] = 1 / (up * squeeze); p[10] = 1 / (far - near); p[14] = far / (far - near); p[15] = 1; this.detail = high / size; }
    else { const f = 1 / Math.tan((fov * Math.PI) / 360); p[0] = f / aspect; p[5] = f; p[10] = near / (far - near); p[14] = (far * near) / (far - near); p[11] = -1; this.detail = 1 / f / 0.57735; if (shift) { p[8] = shift[0]; p[9] = shift[1]; } }
    this.settle(position);
    this.planes[16] = -this.ahead[0]; this.planes[17] = -this.ahead[1]; this.planes[18] = -this.ahead[2]; this.planes[19] = this.ahead[0] * position.x + this.ahead[1] * position.y + this.ahead[2] * position.z + far;
    return true;
  }
  settle(position) {
    const w = this.world.elements;
    this.under.copy(this.projection).invert(); this.clip.multiplyMatrices(this.projection, this.view);
    this.eye[0] = position.x; this.eye[1] = position.y; this.eye[2] = position.z; this.ahead[0] = -w[8]; this.ahead[1] = -w[9]; this.ahead[2] = -w[10];
    const m = this.clip.elements, { planes } = this;
    for (let k = 0; k < 4; k++) { const axis = k >> 1, sign = k & 1 ? -1 : 1, a = m[3] + sign * m[axis], b = m[7] + sign * m[4 + axis], c = m[11] + sign * m[8 + axis], d = m[15] + sign * m[12 + axis], long = Math.hypot(a, b, c) || 1; planes[4 * k] = a / long; planes[4 * k + 1] = b / long; planes[4 * k + 2] = c / long; planes[4 * k + 3] = d / long; }
  }
  write() {
    const { data } = this;
    data.set(this.view.elements, 0); data.set(this.projection.elements, 16); data.set(this.world.elements, 32); data.set(this.under.elements, 48); data.set(this.clip.elements, 64);
    data[80] = this.eye[0]; data[81] = this.eye[1]; data[82] = this.eye[2]; data[83] = desk.time; data[84] = this.wide; data[85] = this.high; data[86] = 1 / this.wide; data[87] = 1 / this.high;
    data[88] = this.near; data[89] = this.far; data[90] = desk.dt; data[91] = desk.frame; data[92] = this.ahead[0]; data[93] = this.ahead[1]; data[94] = this.ahead[2]; data[95] = this.detail; data[96] = this.isMain ? 0 : 1; data[99] = this.isFlat ? 1 : 0; data.set(WIND, 100);
    desk.engine.draw_write(CAMERAS, this.slot * CAMERA_STRIDE, new Uint8Array(data.buffer, 0, 464));
  }
  project(x, y, z, out) {
    const m = this.clip.elements, w = m[3] * x + m[7] * y + m[11] * z + m[15];
    out[0] = ((m[0] * x + m[4] * y + m[8] * z + m[12]) / w) * 0.5 + 0.5; out[1] = 0.5 - ((m[1] * x + m[5] * y + m[9] * z + m[13]) / w) * 0.5; out[2] = (x - this.eye[0]) * this.ahead[0] + (y - this.eye[1]) * this.ahead[1] + (z - this.eye[2]) * this.ahead[2];
    return out[2] > 0;
  }
  ray(u, v, out) {
    const p = this.projection.elements, w = this.world.elements, x = (2 * u - 1 + p[8]) / p[0], y = (1 - 2 * v + p[9]) / p[5];
    if (this.isFlat) { for (let k = 0; k < 3; k++) { out[k] = this.eye[k] + w[k] * x + w[4 + k] * y; out[3 + k] = this.ahead[k]; } return out; }
    const dx = w[0] * x + w[4] * y - w[8], dy = w[1] * x + w[5] * y - w[9], dz = w[2] * x + w[6] * y - w[10], long = Math.hypot(dx, dy, dz);
    out[0] = this.eye[0]; out[1] = this.eye[1]; out[2] = this.eye[2]; out[3] = dx / long; out[4] = dy / long; out[5] = dz / long;
    return out;
  }
}
const ONE = new Vector3(1, 1, 1);
export const main = new View();
main.isMain = true;
export { Matrix4, Vector3, Quaternion };
