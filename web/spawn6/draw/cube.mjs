import { desk } from "./desk.mjs";
import { Texture } from "./gpu.mjs";
import { MAIN_FORMAT } from "./materials.mjs";
import { roomFor, drawRoom } from "./rooms.mjs";
import { shown } from "./rows.mjs";
import { View, main, Matrix4, Vector3, Quaternion } from "./view.mjs";
import { TSL } from "./nodes.mjs";

const SIDES = { low: 128, medium: 192, high: 256, ultra: 384 };
const AHEAD = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
export const TURNS = AHEAD.map(([x, y, z]) => { const front = new Vector3(x, y, z), up = y ? new Vector3(0, 0, y) : new Vector3(0, 1, 0), right = new Vector3().crossVectors(front, up); return new Quaternion().setFromRotationMatrix(new Matrix4().makeBasis(right, up, front.negate())); });
export const fovOf = (side) => (Math.atan(side / (side - 2)) * 360) / Math.PI;
export const CUBE_AT = "fn cube_at(faces: texture_2d_array<f32>, way: vec3<f32>) -> vec4<f32> { let a = abs(way); var face = 0; var ahead = vec3f(1.0, 0.0, 0.0); var up = vec3f(0.0, 1.0, 0.0); if (a.y >= a.x && a.y >= a.z) { let s = select(-1.0, 1.0, way.y >= 0.0); ahead = vec3f(0.0, s, 0.0); up = vec3f(0.0, 0.0, s); face = select(3, 2, s > 0.0); } else if (a.x >= a.z) { let s = select(-1.0, 1.0, way.x >= 0.0); ahead = vec3f(s, 0.0, 0.0); face = select(1, 0, s > 0.0); } else { let s = select(-1.0, 1.0, way.z >= 0.0); ahead = vec3f(0.0, 0.0, s); face = select(5, 4, s > 0.0); } let side = f32(textureDimensions(faces).x); let right = cross(ahead, up); let at = vec2f(dot(way, right), -dot(way, up)) / max(dot(way, ahead), 1e-6) * ((side - 2.0) / side) * 0.5 + 0.5; return vec4f(textureSampleLevel(faces, smooth_clamp, at, face, 0.0).rgb, 1.0); }";
export const cubeAt = TSL.wgslFn(CUBE_AT);

const FACES_AT_LOW = 2, last = { gen: 0, place: null, rides: null, next: 0 };
const eye = new Vector3(), turn = new Quaternion(), pose = new Float64Array(7), views = [], due = [];
export const cube = { texture: null };
export function drawCube(asked, finish) {
  const { world } = desk, side = SIDES[desk.quality] ?? SIDES.high, thing = asked?.parent ? world.named(asked.parent, desk.place) : null, bare = desk.hiddenRows;
  if (asked?.parent && !thing) throw new Error("look.cube rides '" + asked.parent + "', which is not here");
  eye.fromArray(main.eye);
  if (thing) {
    world.poseOf(thing, pose, true);
    const off = asked.eye ?? [0, 0, 0];
    eye.set(off[0] ?? off.x ?? 0, off[1] ?? off.y ?? 0, off[2] ?? off.z ?? 0).applyQuaternion(turn.set(pose[3], pose[4], pose[5], pose[6]));
    eye.x += pose[0]; eye.y += pose[1]; eye.z += pose[2];
  }
  if (!cube.texture) cube.texture = new Texture({ wide: side, high: side, layers: 6, format: MAIN_FORMAT }); else cube.texture.fit(side, side);
  while (views.length < 6) views.push(new View());
  const rides = asked?.parent ?? null, isWhole = desk.quality !== "low" || last.gen !== cube.texture.gen || last.place !== desk.place || last.rides !== rides, first = isWhole ? 0 : last.next, count = isWhole ? 6 : FACES_AT_LOW;
  due.length = 0;
  for (let k = first; k < first + count; k++) { const view = views[k]; view.look(eye, TURNS[k], { fov: fovOf(side), near: Math.min(0.1, main.near), far: main.far, wide: side, high: side }); view.place = desk.place; view.layers = main.layers; view.small = 0.004; view.hides = true; view.write(); due.push(view); }
  if (thing) { desk.hiddenRows = new Set([...(bare ?? []), thing.num]); shown[thing.num]?.see(); }
  try {
    if (!drawRoom(due, roomFor(side, side), { finish: (view, k, room) => finish(view, room, cube.texture, first + k) })) return false;
    last.gen = cube.texture.gen; last.place = desk.place; last.rides = rides; last.next = (first + count) % 6;
    return true;
  } finally { if (thing) { desk.hiddenRows = bare; shown[thing.num]?.see(); } }
}
export function dropCube() { cube.texture?.drop(); cube.texture = null; }
