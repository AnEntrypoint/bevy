import { shade } from "./shade.mjs";

export const schema = "bool";

const SIDES = [[0, 1, 2, 1], [0, 1, 2, -1], [1, 2, 0, 1], [1, 2, 0, -1], [2, 0, 1, 1], [2, 0, 1, -1]];
export function mesh(m) {
  for (const [a, b, c, side] of SIDES) {
    for (const [u, v] of [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]]) {
      const p = [0, 0, 0];
      p[a] = side / 2;
      p[b] = (u * side) / 2;
      p[c] = v / 2;
      m.vertex(p[0], p[1], p[2]);
    }
  }
}
export const shader = `${shade}
fn fragment(c: VertexOutput) -> vec4f { return shaded(tint(c.thing), c.normal); }`;
