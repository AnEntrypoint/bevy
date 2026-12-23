import { build, material } from "lib/mesh";
export { attributes } from "lib/mesh";

export const schema = { pushed: "u32" };
export const surfaces = {}, textures = {};
export const shader = material(surfaces, textures, 0);
export function mesh(m) {
  build(m, (g) => {
    g.color(.7, .09, 70);
    g.roughness(.8);
    g.box([-.5, -.5, -.5], [.5, .5, .5], .05);
  }, surfaces, textures);
}
