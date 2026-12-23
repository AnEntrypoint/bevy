import { shade } from "./shade.mjs";

export const schema = { hop: "f32" };

function lift(time, hop) {
  return Math.abs(Math.sin(time * 2)) * hop;
}
const RINGS = 12, ROUND = 20;
const spot = (i, j) => {
  const a = (i / RINGS) * Math.PI, b = (j / ROUND) * 2 * Math.PI;
  return [Math.sin(a) * Math.cos(b) / 2, Math.cos(a) / 2, Math.sin(a) * Math.sin(b) / 2];
};
export function mesh(m) {
  for (let i = 0; i < RINGS; i++) {
    for (let j = 0; j < ROUND; j++) {
      const a = spot(i, j), b = spot(i + 1, j), c = spot(i + 1, j + 1), d = spot(i, j + 1);
      for (const p of [a, b, c, a, c, d]) m.vertex(...p);
    }
  }
}
export const shader = `${shade}
${lift.wgsl}
fn vertex(v: VertexInput, k: Thing) -> VertexOutput {
  var o: VertexOutput;
  o.at = toWorld(v.at, k) + vec3f(0.0, lift(camera.time, ball_hop(k)), 0.0);
  return o;
}
fn fragment(c: VertexOutput) -> vec4f { return shaded(tint(c.thing), c.normal); }`;
