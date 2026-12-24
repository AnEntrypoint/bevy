import { desk } from "./desk.mjs";
import { drawPass, screenProgram, makeGroup, viewRow, plain } from "./gpu.mjs";
import { COMMON } from "./words.mjs";
import { slotOf } from "./frame.mjs";

const FINAL = COMMON + `@group(1) @binding(0) var hdr: texture_2d<f32>;
fn filmic(c: vec3f) -> vec3f { let m = mat3x3f(0.59719, 0.076, 0.0284, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777); let n = mat3x3f(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602); let v = m * (c / 0.6); let a = v * (v + 0.0245786) - 0.000090537; let b = v * (0.983729 * v + 0.432951) + 0.238081; return clamp(n * (a / b), vec3f(0.0), vec3f(1.0)); }
fn encoded(c: vec3f) -> vec3f { return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308)); }
@fragment fn fragment_(@builtin(position) p: vec4f) -> @location(0) vec4f { return vec4f(encoded(filmic(textureLoad(hdr, vec2i(p.xy), 0).rgb)), 1.0); }`;
let program = null, group = 0, gen = -1;
export const post = {
  after(target, view) {
    program ??= screenProgram("bind 1 0 2 texture f32 2d\ntarget rgba8unorm 15", FINAL, "the last pass");
    if (!program.ready) return;
    if (gen !== target.hdr.gen) { group = makeGroup(program, [viewRow(0, target.hdr)], group || undefined); gen = target.hdr.gen; }
    drawPass({ camera: view.slot, own: slotOf([0]), colours: [{ id: target.shown.id }], items: [plain(program, group)] });
  },
};
