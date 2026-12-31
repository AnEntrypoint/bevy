export const schema = "bool", pipeline = { blend: true, depthWriteEnabled: false };

export function mesh(m) {
  for (const [u, v] of [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]]) m.vertex(u / 2, v / 2, 0);
}
export const shader = `fn fragment(c: VertexOutput) -> vec4f { return vec4f(1.0, 0.0, 0.0, select(0.0, 0.4, c.at.x > 0.0)); }`;
