
const DAMP_FULL_M: f32 = 0.38;
const DAMP_NONE_M: f32 = 0.508;
const DAMP_BY_DEPTH_M = vec2<f32>(0.10, 0.55);
const DAMP_BY_DEPTH_MOST: f32 = 0.7;
const DAMP_TONE = vec3<f32>(0.54, 0.50, 0.45);
const RIM_M = vec2<f32>(0.03, 0.22);
const DUG_RELIEF: f32 = 1.5;
const CRUMB_CELLS = vec2<f32>(2048.0, 8192.0);
const CRUMB_PIXEL_M = vec2<f32>(0.008, 0.05);
const CRUMB_STEP: f32 = 0.35;
const HOLLOW_M = vec2<f32>(0.05, 0.9);
const HOLLOW_SKY: f32 = 0.55;
const SHADED_FROM_M = vec2<f32>(0.02, 0.12);

struct DugSand {
    tone: vec3<f32>,
    fresh: f32,
    crumbs: vec3<f32>,
    depth: f32,
}

fn undug_slope_normal(in: VertexOutput, up: vec3<f32>) -> vec3<f32> {
    return select(normalize(mix(normalize(in.color.xyz), up, NORMAL_TOWARD_UP)), up, terrain.flat_normal > 0.5);
}

fn wrapped_cell(cell: vec3<f32>, cells: f32) -> vec3<f32> {
    return cell - floor(cell / cells) * cells;
}

fn crumb_height(at: vec3<f32>, cells: f32) -> f32 {
    let low = floor(at);
    let part = at - low;
    let s = part * part * (3.0 - 2.0 * part);
    let a = wrapped_cell(low, cells);
    let b = wrapped_cell(low + 1.0, cells);
    let near = mix(
        mix(lattice_hash(a), lattice_hash(vec3<f32>(b.x, a.y, a.z)), s.x),
        mix(lattice_hash(vec3<f32>(a.x, b.y, a.z)), lattice_hash(vec3<f32>(b.x, b.y, a.z)), s.x),
        s.y,
    );
    let far = mix(
        mix(lattice_hash(vec3<f32>(a.x, a.y, b.z)), lattice_hash(vec3<f32>(b.x, a.y, b.z)), s.x),
        mix(lattice_hash(vec3<f32>(a.x, b.y, b.z)), lattice_hash(b), s.x),
        s.y,
    );
    return mix(near, far, s.z);
}

fn crumb_layer(place: vec3<f32>, period_m: f32, cells: f32) -> vec4<f32> {
    let at = place * (cells / period_m);
    let here = crumb_height(at, cells);
    let climb = vec3<f32>(
        crumb_height(at + vec3<f32>(CRUMB_STEP, 0.0, 0.0), cells),
        crumb_height(at + vec3<f32>(0.0, CRUMB_STEP, 0.0), cells),
        crumb_height(at + vec3<f32>(0.0, 0.0, CRUMB_STEP), cells),
    ) - here;
    return vec4<f32>(climb, here);
}

fn dug_sand(in: VertexOutput, rel: vec3<f32>, px_world: f32, up: vec3<f32>) -> DugSand {
    let fresh = in.color.w;
    if (fresh <= 0.0) {
        return DugSand(vec3<f32>(1.0), 0.0, vec3<f32>(0.0), 0.0);
    }
    let delta = in.uv_b.y;
    let depth = max(-delta, 0.0);
    let bed = in.uv_b.x + delta;
    let by_sea = 1.0 - smoothstep(DAMP_FULL_M, DAMP_NONE_M, bed);
    let by_depth = smoothstep(DAMP_BY_DEPTH_M.x, DAMP_BY_DEPTH_M.y, depth) * DAMP_BY_DEPTH_MOST;
    let damp = fresh * max(by_sea, by_depth);
    let rim = 1.0 - smoothstep(RIM_M.x, RIM_M.y, abs(delta));
    let near = 1.0 - smoothstep(CRUMB_PIXEL_M.x, CRUMB_PIXEL_M.y, px_world);
    var layers = vec4<f32>(0.0);
    if (near > 0.0) {
        let period_m = terrain.def_radius / PLANET_RADIUS_M * TEX_TILE_M * 8.0;
        let place = rel + sand.tex_cam_frac;
        layers = crumb_layer(place, period_m, CRUMB_CELLS.x) * 0.6 + crumb_layer(place, period_m, CRUMB_CELLS.y) * 0.4;
    }
    let amount = fresh * near * mix(0.45, 1.0, rim) * mix(1.0, 0.6, damp);
    let across = layers.xyz - up * dot(layers.xyz, up);
    let tone = mix(vec3<f32>(1.0), DAMP_TONE, damp) * (1.0 + layers.w * 0.22 * amount);
    return DugSand(tone, fresh, -across * (0.9 * amount), depth);
}

fn dug_relief(n: vec3<f32>, up: vec3<f32>, in: VertexOutput, dug: DugSand) -> vec3<f32> {
    if (dug.fresh <= 0.0) {
        return select(n, normalize(up + (n - up) * terrain.relief_shade), terrain.relief_shade > 1.0);
    }
    let base = normalize(in.color.xyz);
    let leaned = normalize(mix(base, up, NORMAL_TOWARD_UP));
    let shaded = select(leaned, up + (leaned - up) * terrain.relief_shade, terrain.relief_shade > 1.0);
    let tilt = normalize(in.world_normal) - base;
    return normalize(normalize(shaded) + tilt * DUG_RELIEF + dug.crumbs);
}

fn sun_reaching(in: VertexOutput, facing: vec3<f32>) -> f32 {
    if (lights.n_directional_lights == 0u || (lights.directional_lights[0].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u) {
        return 1.0;
    }
    let toward_view = vec4<f32>(view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z);
    return fetch_directional_shadow(0u, in.world_position, facing, dot(toward_view, in.world_position), in.position.xy);
}

fn dug_lit(albedo: vec3<f32>, n: vec3<f32>, up: vec3<f32>, in: VertexOutput, dug: DugSand) -> vec3<f32> {
    let full = legacy_lit(albedo, n, up);
    if (dug.depth <= SHADED_FROM_M.x) {
        return full;
    }
    let sky = legacy_lit(albedo, -frame_terms().sun_dir, up);
    let shaded = smoothstep(SHADED_FROM_M.x, SHADED_FROM_M.y, dug.depth);
    let sun = mix(1.0, sun_reaching(in, normalize(in.world_normal)), shaded);
    let open = mix(1.0, HOLLOW_SKY, smoothstep(HOLLOW_M.x, HOLLOW_M.y, dug.depth));
    return sky * open + (full - sky) * sun;
}
