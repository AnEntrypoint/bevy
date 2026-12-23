import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::{STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT, STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};

struct GroundLook {
    bare: vec4<f32>,
    cells: vec2<f32>,
    painted: f32,
    unlit: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> look: GroundLook;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var control: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var control_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var detail: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var detail_sampler: sampler;

const UV_PER_CELL: f32 = 0.25;
const TINT_GRASS = vec3<f32>(0.5, 0.5, 0.5);
const TINT_DIRT = vec3<f32>(1.92, 1.36, 1.35);
const TINT_LANE = vec3<f32>(1.0, 1.0, 1.0);
const TINT_ROCK = vec3<f32>(0.7, 0.7, 0.7);
const GRASS_LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
const GRASS_SATURATION: f32 = 1.3;
const VARIANT_UV_SCALE: f32 = 1.68;
const VARIANT_WARP: f32 = 1.1;
const VARIANT_SEED: f32 = 4.0;
const WARP_BROAD_X = vec4<f32>(0.011, 1.3, 0.8, 0.017);
const WARP_BROAD_Z = vec4<f32>(0.013, -0.7, 0.6, 0.021);
const WARP_FINE_X = vec3<f32>(0.031, 0.007, 2.1);
const WARP_FINE_Z = vec3<f32>(0.029, -0.005, 1.9);
const WARP_SHARES = vec3<f32>(0.6, 0.7, 0.3);
const HEIGHT_BIAS: f32 = 0.6;
const SPLAT_BAND: f32 = 0.4;
const ROCK_LO: f32 = 0.35;
const ROCK_HI: f32 = 0.65;
const ROCK_DISP_SCALE: f32 = 0.4;
const FLAT_LIGHT: f32 = 1.262994985;
const SLOPE_RANGE: f32 = 1.2;
const CELL_EDGE: f32 = 0.0625;

struct Spot {
    at: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
}

fn layer_warp(at: vec2<f32>, seed: f32) -> vec2<f32> {
    let broad = vec2<f32>(
        sin(at.y * WARP_BROAD_X.x + seed * WARP_BROAD_X.y + WARP_BROAD_X.z * sin(at.x * WARP_BROAD_X.w + seed)),
        cos(at.x * WARP_BROAD_Z.x + seed * WARP_BROAD_Z.y + WARP_BROAD_Z.z * sin(at.y * WARP_BROAD_Z.w - seed)),
    );
    let fine = vec2<f32>(
        sin(dot(vec3<f32>(at.x, at.y, seed), WARP_FINE_X)),
        cos(dot(vec3<f32>(at.y, at.x, seed), WARP_FINE_Z)),
    );
    return WARP_SHARES.x * (WARP_SHARES.y * broad + WARP_SHARES.z * fine);
}

fn detail_at(spot: Spot, layer: i32, seed: f32, scale: f32, warp: f32) -> vec4<f32> {
    let per_cell = UV_PER_CELL * scale;
    let uv = spot.at * per_cell + warp * layer_warp(spot.at, seed);
    return textureSampleGrad(detail, detail_sampler, uv, layer, spot.dx * per_cell, spot.dy * per_cell);
}

fn cell_uv(spot: Spot) -> vec2<f32> {
    let from_centre = spot.at - 0.5;
    let share = fract(from_centre);
    let edge = clamp(abs(spot.dx) + abs(spot.dy), vec2<f32>(CELL_EDGE), vec2<f32>(1.0));
    let along = clamp((share - 0.5) / edge + 0.5, vec2<f32>(0.0), vec2<f32>(1.0));
    return (floor(from_centre) + along + 0.5) / look.cells;
}

fn blend_weights(held: vec3<f32>, heights: vec3<f32>) -> vec3<f32> {
    let score = held + (heights - 0.5) * HEIGHT_BIAS;
    let top = max(score.x, max(score.y, score.z));
    let kept = smoothstep(vec3<f32>(top - 2.0 * SPLAT_BAND), vec3<f32>(top), score) * held;
    let total = kept.x + kept.y + kept.z;
    if total > 1e-4 {
        return kept / total;
    }
    return held / max(held.x + held.y + held.z, 1e-4);
}

fn linear_of(shown: vec3<f32>) -> vec3<f32> {
    let low = shown / 12.92;
    let high = pow((shown + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, shown <= vec3<f32>(0.04045));
}

fn painted_ground(spot: Spot) -> vec3<f32> {
    let weights = textureSampleLevel(control, control_sampler, spot.at / look.cells, 0, 0.0);
    let cell = textureSampleLevel(control, control_sampler, cell_uv(spot), 1, 0.0);
    var grass = detail_at(spot, 0, 0.0, 1.0, 1.0);
    let dirt = detail_at(spot, 1, 1.0, 1.0, 1.0);
    let lane = detail_at(spot, 2, 2.0, 1.0, 1.0);
    let rock = detail_at(spot, 3, 3.0, 1.0, 1.0);
    if cell.r > 0.0 {
        grass = mix(grass, detail_at(spot, 0, VARIANT_SEED, VARIANT_UV_SCALE, VARIANT_WARP), cell.r);
    }
    let toned = grass.rgb * TINT_GRASS;
    let grass_colour = mix(vec3<f32>(dot(toned, GRASS_LUMA)), toned, GRASS_SATURATION);
    let blend = blend_weights(weights.rgb, vec3<f32>(grass.a, dirt.a, lane.a));
    let soil = blend.x * grass_colour + blend.y * dirt.rgb * TINT_DIRT + blend.z * lane.rgb * TINT_LANE;
    let rock_share = smoothstep(ROCK_LO, ROCK_HI, weights.a + (rock.a - 0.5) * ROCK_DISP_SCALE);
    let shown = clamp(mix(soil, rock.rgb * TINT_ROCK, rock_share) * FLAT_LIGHT, vec3<f32>(0.0), vec3<f32>(1.0));
    let slope = dot(cell.gb, vec2<f32>(65280.0, 255.0)) / 65535.0 * SLOPE_RANGE;
    return linear_of(min(shown * slope, vec3<f32>(1.0)));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    let at = in.uv * look.cells;
    let spot = Spot(at, dpdx(at), dpdy(at));
    var colour = look.bare.rgb;
    if look.painted > 0.5 {
        colour = painted_ground(spot);
    }
    var pbr_input = pbr_input_from_vertex_output(in, is_front, false);
    pbr_input.material.base_color = vec4<f32>(colour, 1.0);
    pbr_input.material.perceptual_roughness = 1.0;
    pbr_input.material.reflectance = vec3<f32>(0.0);
    pbr_input.material.flags |= STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
    var out: FragmentOutput;
    if look.unlit > 0.5 {
        pbr_input.material.flags |= STANDARD_MATERIAL_FLAGS_UNLIT_BIT;
        out.color = pbr_input.material.base_color;
    } else {
        out.color = apply_pbr_lighting(pbr_input);
    }
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
