struct FireView {
    eye_time: vec4<f32>,
    right_width: vec4<f32>,
    up_height: vec4<f32>,
    forward_p22: vec4<f32>,
    lens: vec4<f32>,
    clip_from_world: mat4x4<f32>,
    sun: vec4<f32>,
    sun_colour: vec4<f32>,
    ambient: vec4<f32>,
    wind: vec4<f32>,
    zenith: vec4<f32>,
    counts: vec4<u32>,
    lights: array<vec4<f32>, 16>,
}

struct Hearth {
    corner_cell: vec4<f32>,
    side_lean: vec4<f32>,
    up_count: vec4<f32>,
    other_lean: vec4<f32>,
    power_seed_below: vec4<f32>,
    emitters: array<vec4<f32>, 32>,
}

struct Puff {
    at_birth: vec4<f32>,
    velocity_size: vec4<f32>,
    colour_life: vec4<f32>,
    kind_seed: vec4<f32>,
}

@group(0) @binding(0) var<uniform> fire: FireView;
@group(0) @binding(1) var<storage, read> hearths: array<Hearth>;
@group(0) @binding(2) var volume: texture_3d<f32>;
@group(0) @binding(3) var shade: texture_3d<f32>;
@group(0) @binding(4) var smooth_sampler: sampler;
@group(0) @binding(5) var depth: texture_depth_2d;
@group(0) @binding(6) var scene: texture_2d<f32>;
@group(0) @binding(7) var vapour: texture_2d<f32>;
@group(0) @binding(8) var<storage, read> puffs: array<Puff>;
@group(0) @binding(9) var volume_out: texture_storage_3d<rgba16float, write>;
@group(0) @binding(10) var shade_out: texture_storage_3d<rgba16float, write>;

const CELLS: vec3<f32> = vec3<f32>(48.0, 96.0, 48.0);
const CELL_M: f32 = 0.1;
const HEARTH_LAYERS: f32 = 4.0;
const SMALL_UNIT: f32 = 0.5;
const SMALL_HALF_M: f32 = 1.3;
const SMALL_TALL_M: f32 = 4.4;
const LIGHT_MOST: f32 = 1.0;
const SMOKE_SIGMA: f32 = 2.0;
const SMOKE_BREAKUP: f32 = 2.1;
const SMOKE_ALBEDO: vec3<f32> = vec3<f32>(0.31, 0.345, 0.4);
const SOOT_ALBEDO: vec3<f32> = vec3<f32>(0.1, 0.1, 0.105);
const FLAME_EDGE: f32 = 0.1;
const FLAME_DETAIL_FROM: f32 = 0.012;
const SKIP_M: f32 = 0.2;
const SMOKE_STEP_M: f32 = 0.12;
const CURL_M: f32 = 0.34;
const PLUME_LIFE_S: f32 = 16.0;
const PLUMES: u32 = 16u;
const EMBER_LIFE_S: f32 = 2.0;
const EMBERS: u32 = 40u;
const WRAP_S: f32 = 4096.0;
const FIRE_INV_PI: f32 = 0.31830987;
const FIRE_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn lattice(p: vec3<i32>) -> f32 {
    let q = vec3<u32>(p & vec3<i32>(255));
    var h = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u) ^ (q.z * 0xc2b2ae3du);
    h = (h ^ (h >> 15u)) * 0x85ebca6bu;
    h = (h ^ (h >> 13u)) * 0xc2b2ae35u;
    return f32((h ^ (h >> 16u)) & 0xffffffu) / 16777215.0;
}

fn swirl(p: vec3<f32>) -> f32 {
    let cell = floor(p);
    let part = p - cell;
    let ease = part * part * (3.0 - 2.0 * part);
    let c = vec3<i32>(cell);
    let low = mix(
        mix(lattice(c), lattice(c + vec3<i32>(1, 0, 0)), ease.x),
        mix(lattice(c + vec3<i32>(0, 1, 0)), lattice(c + vec3<i32>(1, 1, 0)), ease.x),
        ease.y,
    );
    let high = mix(
        mix(lattice(c + vec3<i32>(0, 0, 1)), lattice(c + vec3<i32>(1, 0, 1)), ease.x),
        mix(lattice(c + vec3<i32>(0, 1, 1)), lattice(c + vec3<i32>(1, 1, 1)), ease.x),
        ease.y,
    );
    return mix(low, high, ease.z);
}

fn dice(seed: f32, n: f32) -> f32 {
    return fract(sin(seed * 78.233 + n * 12.9898) * 43758.547);
}

fn flame_colour(t: f32) -> vec3<f32> {
    let a = vec3<f32>(0.34, 0.018, 0.0);
    let b = vec3<f32>(0.82, 0.085, 0.001);
    let c = vec3<f32>(1.15, 0.23, 0.006);
    let d = vec3<f32>(1.45, 0.54, 0.035);
    let e = vec3<f32>(1.9, 1.25, 0.36);
    var colour = mix(a, b, smoothstep(0.08, 0.36, t));
    colour = mix(colour, c, smoothstep(0.32, 0.62, t));
    colour = mix(colour, d, smoothstep(0.6, 0.86, t));
    return mix(colour, e, smoothstep(0.86, 1.04, t));
}

fn flame_height(n: u32, seed: f32, time: f32, power: f32, radius: f32) -> f32 {
    let own = f32(n) * 2.39 + seed * 1.7;
    let beat = sin(time * (2.1 + 1.3 * fract(own * 0.618)) + own * 4.0) * sin(time * (3.4 + 1.7 * fract(own * 0.377)) + own * 9.0);
    return (0.4 + 1.55 * sqrt(power)) * (0.75 + 0.9 * radius) * (1.0 + 0.45 * beat);
}

fn unit_of(index: u32) -> f32 {
    return hearths[index].power_seed_below.w;
}

var<workgroup> tall: array<f32, 16>;

@compute @workgroup_size(4, 4, 4)
fn cs_fire(@builtin(global_invocation_id) id: vec3<u32>, @builtin(local_invocation_index) lane: u32) {
    let index = id.z / u32(CELLS.z);
    let cell = vec3<f32>(f32(id.x), f32(id.y), f32(id.z % u32(CELLS.z))) + 0.5;
    let p = cell * CELL_M;
    let unit = unit_of(index);
    let is_small = unit < SMALL_UNIT;
    let time = fire.eye_time.w * inverseSqrt(unit);
    let seed = hearths[index].power_seed_below.y;
    let count = u32(hearths[index].up_count.w);
    if (lane < count) {
        tall[lane] = flame_height(lane, seed, time, hearths[index].emitters[lane * 2u + 1u].x, hearths[index].emitters[lane * 2u].w);
    }
    workgroupBarrier();
    let aside = abs(p.xz - CELLS.xz * CELL_M * 0.5);
    if (is_small && (p.y > SMALL_TALL_M || max(aside.x, aside.y) > SMALL_HALF_M)) {
        textureStore(volume_out, vec3<i32>(id), vec4<f32>(0.0));
        return;
    }
    let shift = vec3<f32>(seed * 3.0, 0.0, seed * 5.0);
    let lean = vec2<f32>(hearths[index].side_lean.w, hearths[index].other_lean.w);
    var in_flame = false;
    var in_smoke = false;
    for (var n = 0u; n < count; n++) {
        let place = hearths[index].emitters[n * 2u];
        let height = tall[n];
        let h = p.y - place.y;
        let away = length(p.xz - place.xz + lean * max(h, 0.0) * 0.6);
        in_flame = in_flame || (h > -0.6 && h < height * 1.45 + 0.4 && away < place.w * 1.6 + 0.35 + 0.3 * max(h, 0.0));
        let lifted = max(h - height * 0.35, 0.0);
        in_smoke = in_smoke || (!is_small && lifted > 0.0 && length(p.xz - place.xz) < place.w * 2.2 + 0.7 + lifted * 0.65);
    }
    if (!in_flame && !in_smoke) {
        textureStore(volume_out, vec3<i32>(id), vec4<f32>(0.0));
        return;
    }
    let slow = p * 1.9 + shift - vec3<f32>(0.0, time * 2.6, 0.0);
    let bend = vec3<f32>(swirl(slow), swirl(slow + 37.0), swirl(slow + 71.0)) - 0.5;
    let fast = p * 4.3 + shift + bend * 1.5 - vec3<f32>(0.0, time * 7.0, 0.0);
    let curl = vec3<f32>(swirl(fast), swirl(fast + 19.0), swirl(fast + 53.0)) - 0.5;
    var turbulence = 0.5;
    if (in_flame) {
        let coarse = swirl(vec3<f32>(p.x * 3.4, p.y * 2.3 - time * 5.6, p.z * 3.4) + bend * 2.4 + shift);
        let small = swirl(vec3<f32>(p.x * 7.6, p.y * 5.4 - time * 11.5, p.z * 7.6) + curl * 2.6 + shift);
        turbulence = coarse * 0.68 + small * 0.32;
    }
    var fuel = 0.0;
    var fuel_above = 0.0;
    var fuel_weight = 0.0;
    var smoke = 0.0;
    for (var n = 0u; n < count; n++) {
        let place = hearths[index].emitters[n * 2u];
        let look = hearths[index].emitters[n * 2u + 1u];
        let power = look.x;
        let leaf = look.y;
        let height = tall[n];
        let h = p.y - place.y;
        if (in_flame) {
            let lifted_h = h + bend.y * 0.45 * clamp(h, 0.0, 1.0);
            let rise = lifted_h / height;
            let above = max(rise, 0.0);
            let warp = bend.xz * (0.1 + 0.95 * min(above, 1.5)) + curl.xz * (0.1 + 0.35 * min(above, 1.3));
            let arm_from = p.xz - place.xz + lean * max(h, 0.0) * (1.0 - 0.55 * min(above, 1.0)) + warp * (0.35 + place.w);
            let waist = place.w * (1.25 + 0.35 * leaf) * (1.0 - 0.7 * smoothstep(0.0, 1.15, above)) * smoothstep(-0.3, 0.03, rise);
            let core = clamp(1.0 - length(arm_from) / max(waist, 0.01), 0.0, 1.0);
            let held = smoothstep(0.0, 0.55, core) * (1.0 - smoothstep(0.3, 1.35, above)) * (0.55 + 0.45 * sqrt(power));
            fuel = max(fuel, held) + held * min(fuel, held) * 0.3;
            fuel_above += held * above;
            fuel_weight += held;
        }
        if (in_smoke) {
            let lifted = max(h - height * 0.35, 0.0);
            let spread = place.w * 0.9 + lifted * 0.22;
            let drift = p.xz - place.xz + (bend.xz * 1.5 + curl.xz * 0.5) * min(lifted, 3.0) * 0.55;
            let column = exp(-dot(drift, drift) / max(spread * spread, 0.001));
            let thin = (place.w * place.w * 1.6) / max(spread * spread, 0.02);
            smoke += column * smoothstep(0.0, height * 0.9, lifted) * min(thin, 1.0) * power * (0.7 + 0.9 * leaf);
        }
    }
    let up_share = min(fuel_above / max(fuel_weight, 0.0001), 1.2);
    var flare = 0.5;
    if (fuel > 0.0) {
        flare = swirl(vec3<f32>(p.x * 1.5, p.y * 0.8 - time * 2.1, p.z * 1.5) + bend + shift.zyx);
    }
    var heat = fuel * (1.12 - 0.15 * up_share) + (turbulence - 0.52) * (1.25 + 2.3 * up_share) + (flare - 0.55) * 1.1 - 0.12 * up_share;
    heat *= smoothstep(0.0, 0.12, fuel);
    if (smoke > 0.0) {
        let billow = swirl(p * 2.1 + shift + bend * 1.6 - vec3<f32>(0.0, time * 1.9, 0.0)) * 0.65 + swirl(p * 5.3 + shift + curl * 1.6 - vec3<f32>(0.0, time * 3.6, 0.0)) * 0.35;
        smoke *= smoothstep(0.23, 0.77, billow) * 1.9;
    }
    let share = cell / CELLS;
    let walls = smoothstep(0.0, 0.1, share.x) * smoothstep(0.0, 0.1, 1.0 - share.x) * smoothstep(0.0, 0.1, share.z) * smoothstep(0.0, 0.1, 1.0 - share.z);
    smoke *= walls * (1.0 - smoothstep(0.76, 0.99, share.y)) * select(1.0, 0.0, is_small);
    textureStore(volume_out, vec3<i32>(id), vec4<f32>(clamp(heat, 0.0, 1.0) * walls, smoke, curl.x * CURL_M, curl.z * CURL_M));
}

fn sheared(index: u32, v: vec3<f32>) -> vec3<f32> {
    let q = vec3<f32>(dot(v, hearths[index].side_lean.xyz), dot(v, hearths[index].up_count.xyz), dot(v, hearths[index].other_lean.xyz));
    return vec3<f32>(q.x - hearths[index].side_lean.w * q.y, q.y, q.z - hearths[index].other_lean.w * q.y);
}

fn volume_point(index: u32, world: vec3<f32>) -> vec3<f32> {
    let below = hearths[index].power_seed_below.z;
    let lean = vec3<f32>(hearths[index].side_lean.w, 0.0, hearths[index].other_lean.w);
    return sheared(index, world - hearths[index].corner_cell.xyz) + lean * below;
}

fn volume_uv(index: u32, p: vec3<f32>) -> vec3<f32> {
    let share = clamp(p / (CELLS * CELL_M), vec3<f32>(0.5) / CELLS, 1.0 - vec3<f32>(0.5) / CELLS);
    return vec3<f32>(share.xy, (share.z + f32(index)) / HEARTH_LAYERS);
}

fn shade_uv(index: u32, p: vec3<f32>) -> vec3<f32> {
    let share = clamp(p / (CELLS * CELL_M), vec3<f32>(1.0) / CELLS, 1.0 - vec3<f32>(1.0) / CELLS);
    return vec3<f32>(share.xy, (share.z + f32(index)) / HEARTH_LAYERS);
}

@compute @workgroup_size(4, 4, 4)
fn cs_shade(@builtin(global_invocation_id) id: vec3<u32>) {
    let deep = u32(CELLS.z) / 2u;
    let index = id.z / deep;
    if (unit_of(index) < SMALL_UNIT) {
        textureStore(shade_out, vec3<i32>(id), vec4<f32>(1.0, 0.0, 0.0, 1.0));
        return;
    }
    let box_size = CELLS * CELL_M;
    var p = (vec3<f32>(f32(id.x), f32(id.y), f32(id.z % deep)) + 0.5) * CELL_M * 2.0;
    let along = sheared(index, fire.sun.xyz);
    var thick = 0.0;
    var step = 0.16;
    for (var n = 0; n < 9; n++) {
        p += along * step;
        if (any(p < vec3<f32>(0.0)) || any(p > box_size)) {
            break;
        }
        thick += textureSampleLevel(volume, smooth_sampler, volume_uv(index, p), 0.0).g * step;
        step *= 1.32;
    }
    textureStore(shade_out, vec3<i32>(id), vec4<f32>(exp(-thick * SMOKE_SIGMA * 1.4), 0.0, 0.0, 1.0));
}

fn view_ray(pixel: vec2<f32>) -> vec3<f32> {
    let ndc = pixel / vec2<f32>(fire.right_width.w, fire.up_height.w) * 2.0 - 1.0;
    return fire.forward_p22.xyz + fire.right_width.xyz * ndc.x - fire.up_height.xyz * ndc.y;
}

fn scene_distance(pixel: vec2<i32>) -> f32 {
    let last = vec2<i32>(textureDimensions(depth)) - 1;
    let d = textureLoad(depth, clamp(pixel, vec2<i32>(0), last), 0);
    return select(fire.lens.x / max(fire.forward_p22.w + d, 0.0000001), 1000000.0, d <= 0.0);
}

fn slice_share(pixel: vec2<f32>) -> f32 {
    let odd = vec2<u32>(pixel) & vec2<u32>(1u);
    return f32((odd.x ^ odd.y) * 2u + odd.y) * 0.25;
}

struct MarchVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(flat) index: u32,
}

const BOX_CORNERS: array<u32, 36> = array<u32, 36>(0u, 2u, 1u, 1u, 2u, 3u, 4u, 5u, 6u, 5u, 7u, 6u, 0u, 1u, 4u, 1u, 5u, 4u, 2u, 6u, 3u, 3u, 6u, 7u, 0u, 4u, 2u, 2u, 4u, 6u, 1u, 3u, 5u, 3u, 7u, 5u);

@vertex
fn vs_march(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> MarchVarying {
    var corners = BOX_CORNERS;
    let bits = corners[vertex];
    let q = vec3<f32>(f32(bits & 1u), f32((bits >> 1u) & 1u), f32(bits >> 2u)) * CELLS * hearths[index].corner_cell.w;
    let above = q.y - hearths[index].power_seed_below.z;
    let world = hearths[index].corner_cell.xyz
        + hearths[index].side_lean.xyz * (q.x + hearths[index].side_lean.w * above)
        + hearths[index].up_count.xyz * q.y
        + hearths[index].other_lean.xyz * (q.z + hearths[index].other_lean.w * above);
    var out: MarchVarying;
    out.clip_position = fire.clip_from_world * vec4<f32>(world, 1.0);
    out.index = index;
    return out;
}

@fragment
fn fs_march(in: MarchVarying) -> @location(0) vec4<f32> {
    let pixel = floor(in.clip_position.xy) * 2.0 + 1.0;
    let ray = view_ray(pixel);
    let index = in.index;
    let unit = unit_of(index);
    let start = volume_point(index, fire.eye_time.xyz) / unit;
    let along = sheared(index, ray) / unit;
    let safe = select(along, vec3<f32>(0.0000001), abs(along) < vec3<f32>(0.0000001));
    let box_size = CELLS * CELL_M;
    let a = -start / safe;
    let b = (box_size - start) / safe;
    let near = min(a, b);
    let far = max(a, b);
    let behind = scene_distance(vec2<i32>(pixel));
    let enter = max(max(near.x, max(near.y, near.z)), 0.02);
    let leave = min(min(far.x, min(far.y, far.z)), behind);
    if (leave <= enter) {
        discard;
    }
    let long_ = length(ray) / unit;
    let below = hearths[index].power_seed_below.z / unit;
    let fine_m = fire.lens.y * clamp(length(start - vec3<f32>(box_size.x * 0.5, below, box_size.z * 0.5)) * 0.04, 1.0, 4.0);
    let slice = fine_m * unit;
    let leap = max(floor(SKIP_M / fine_m), 2.0);
    let smoke_slices = max(ceil(SMOKE_STEP_M / fine_m), 1.0);
    let most = u32(fire.lens.w);
    let sun_light = fire.sun_colour.xyz * FIRE_INV_PI;
    let facing = dot(normalize(ray), fire.sun.xyz);
    let phase = 0.75 + 0.9 * pow(max(facing, 0.0), 6.0);
    let hearth_glow = min(hearths[index].power_seed_below.x, 5.0);
    let time = fire.eye_time.w * inverseSqrt(unit);
    let seed = hearths[index].power_seed_below.y;
    let shift = vec3<f32>(seed * 3.0, 0.0, seed * 5.0);
    var t = (floor(enter / slice) + 1.0 + slice_share(in.clip_position.xy)) * slice;
    var skipped = true;
    var resolved = 0.0;
    var light = vec3<f32>(0.0);
    var through = 1.0;
    for (var n = 0u; n < most; n++) {
        if (t >= leave || through < 0.01) {
            break;
        }
        let p = start + along * t;
        let held = textureSampleLevel(volume, smooth_sampler, volume_uv(index, p), 0.0);
        if (held.r < FLAME_DETAIL_FROM && held.g < 0.004) {
            if (t < resolved) {
                t += slice;
            } else {
                t += slice * leap;
                skipped = true;
            }
            continue;
        }
        if (skipped) {
            skipped = false;
            resolved = t;
            t -= slice * min(leap - 1.0, floor((t - enter) / slice));
            continue;
        }
        let burning = held.r >= FLAME_DETAIL_FROM;
        let ahead = slice * select(smoke_slices, 1.0, burning);
        let metres = min(ahead, leave - t) * long_;
        let soft = clamp((behind - t) * 5.0 / unit, 0.0, 1.0);
        let q = p + vec3<f32>(held.b, 0.0, held.a) * (0.35 + 0.65 * (1.0 - held.r));
        var forks = swirl(vec3<f32>(q.x * 13.0, q.y * 8.5 - time * 14.0, q.z * 13.0) + shift);
        if (burning) {
            forks = clamp(forks + (swirl(vec3<f32>(q.x * 31.0 + forks * 2.0, q.y * 19.0 - time * 27.0, q.z * 31.0) + shift) - 0.5) * 0.55, 0.0, 1.0);
        }
        var glow = 0.0;
        if (burning) {
            let lick = smoothstep(0.2, 0.8, forks);
            let heat = held.r + (forks - 0.5) * (0.75 - 0.4 * held.r) * smoothstep(FLAME_DETAIL_FROM, 0.2, held.r);
            glow = smoothstep(FLAME_EDGE, 0.75, heat);
            let cover = 1.0 - exp(-glow * metres * (5.0 + 11.0 * glow) * soft);
            light += through * cover * flame_colour(heat * (0.55 + 0.45 * heat)) * (0.5 + 1.0 * lick);
            through *= 1.0 - cover * (0.4 + 0.3 * glow);
        }
        let torn = smoothstep(0.3, 0.74, forks * 0.6 + held.g * 0.4) * SMOKE_BREAKUP;
        let dark = 1.0 - exp(-held.g * SMOKE_SIGMA * torn * (1.0 - glow) * metres * soft);
        if (dark > 0.0005) {
            let sun_through = textureSampleLevel(shade, smooth_sampler, shade_uv(index, p), 0.0).r;
            let height = p.y - below;
            let albedo = mix(SOOT_ALBEDO, SMOKE_ALBEDO, smoothstep(0.4, 4.2, height));
            let lit = albedo * (sun_light * sun_through * phase + fire.ambient.xyz) + vec3<f32>(0.55, 0.17, 0.035) * hearth_glow * exp(-max(height - 0.4, 0.0) * 1.7) * 0.12;
            light += through * dark * lit;
            through *= 1.0 - dark;
        }
        t += ahead;
    }
    return vec4<f32>(light, 1.0 - through);
}

struct CloudVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) colour_alpha: vec4<f32>,
    @location(2) @interpolate(flat) seed_size_age: vec3<f32>,
}

fn quad_corner(vertex: u32) -> vec2<f32> {
    let x = f32(vertex == 1u || vertex == 2u || vertex == 4u) * 2.0 - 1.0;
    let y = f32(vertex == 2u || vertex == 4u || vertex == 5u) * 2.0 - 1.0;
    return vec2<f32>(x, y);
}

fn cloud(centre: vec3<f32>, size: f32, corner: vec2<f32>, colour: vec3<f32>, alpha: f32, seed: f32, age: f32) -> CloudVarying {
    let right = normalize(fire.right_width.xyz);
    let up = normalize(fire.up_height.xyz);
    var out: CloudVarying;
    out.clip_position = select(vec4<f32>(0.0), fire.clip_from_world * vec4<f32>(centre + (right * corner.x + up * corner.y) * size, 1.0), alpha > 0.002);
    out.corner = corner;
    out.colour_alpha = vec4<f32>(colour, alpha);
    out.seed_size_age = vec3<f32>(seed, size, age);
    return out;
}

@vertex
fn vs_puff(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> CloudVarying {
    let puff = puffs[instance];
    var age = fire.eye_time.w - puff.at_birth.w;
    age += select(0.0, WRAP_S, age < -WRAP_S * 0.5);
    let life = puff.colour_life.w;
    let run = clamp(age / life, 0.0, 1.0);
    let steam = puff.kind_seed.x > 0.5;
    let glide = (1.0 - exp(-1.9 * max(age, 0.0))) / 1.9;
    let sink = select(-0.05, 0.35, steam) * max(age, 0.0);
    let centre = puff.at_birth.xyz + puff.velocity_size.xyz * glide + fire.wind.xyz * (max(age, 0.0) - glide) * 0.45 + fire.zenith.xyz * sink;
    let size = puff.velocity_size.w * (0.6 + 2.6 * sqrt(run));
    let alpha = select(0.0, smoothstep(0.0, 0.06, run) * pow(1.0 - run, 1.6) * select(0.5, 0.62, steam), age >= 0.0 && age < life);
    return cloud(centre, size, quad_corner(vertex), puff.colour_life.xyz, alpha, puff.kind_seed.y * 40.0, age);
}

@vertex
fn vs_plume(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> CloudVarying {
    let index = instance / PLUMES;
    let slot = f32(instance % PLUMES);
    let turn = fire.eye_time.w / PLUME_LIFE_S + slot / f32(PLUMES);
    let run = fract(turn);
    let age = run * PLUME_LIFE_S;
    let seed = slot * 3.7 + (floor(turn) % 64.0) * 1.3 + hearths[index].power_seed_below.y;
    let size_m = CELLS * hearths[index].corner_cell.w;
    let lifted = 7.4 - hearths[index].power_seed_below.z;
    let up = hearths[index].up_count.xyz;
    var centre = hearths[index].corner_cell.xyz
        + hearths[index].side_lean.xyz * (size_m.x * 0.5 + hearths[index].side_lean.w * lifted)
        + hearths[index].other_lean.xyz * (size_m.z * 0.5 + hearths[index].other_lean.w * lifted)
        + up * 7.4;
    centre += fire.wind.xyz * age * 0.8 + up * (1.5 * (1.0 - exp(-age * 0.22)) / 0.22);
    centre += (vec3<f32>(dice(seed, 1.0), dice(seed, 2.0), dice(seed, 3.0)) - 0.5) * (0.5 + age * 0.35);
    let size = 0.75 + 0.62 * age;
    let power = 1.0 - exp(-hearths[index].power_seed_below.x * 0.55);
    let alpha = select(smoothstep(0.0, 0.1, run) * pow(1.0 - run, 2.2) * 0.4 * power, 0.0, unit_of(index) < SMALL_UNIT);
    return cloud(centre, size, quad_corner(vertex), SMOKE_ALBEDO, alpha, seed, age);
}

@fragment
fn fs_cloud(in: CloudVarying) -> @location(0) vec4<f32> {
    let radius = length(in.corner);
    if (radius >= 1.0) {
        discard;
    }
    let seed = in.seed_size_age.x;
    let round_ = sqrt(max(1.0 - radius * radius, 0.0));
    let at = vec3<f32>(in.corner * 2.1, in.seed_size_age.z * 0.12) + vec3<f32>(seed, seed * 1.7, seed * 0.6) + 128.0;
    let right = normalize(fire.right_width.xyz);
    let up = normalize(fire.up_height.xyz);
    let forward = normalize(fire.forward_p22.xyz);
    let toward = vec2<f32>(dot(fire.sun.xyz, right), dot(fire.sun.xyz, up));
    let here = swirl(at) * 0.6 + swirl(at * 2.6) * 0.28 + swirl(at * 5.9) * 0.12;
    let ahead_at = at + vec3<f32>(toward * 0.45, 0.0);
    let ahead = swirl(ahead_at) * 0.65 + swirl(ahead_at * 2.6) * 0.35;
    let body = smoothstep(0.0, 0.75, round_ * 1.25 - (1.0 - here) * 0.95);
    let centre_distance = 1.0 / in.clip_position.w;
    let behind = scene_distance(vec2<i32>(floor(in.clip_position.xy) * 2.0 + 1.0));
    let soft = clamp((behind - centre_distance) / max(in.seed_size_age.y * 0.6, 0.05), 0.0, 1.0) * smoothstep(0.1, 1.2, centre_distance);
    let alpha = body * in.colour_alpha.w * soft;
    let normal = right * in.corner.x + up * in.corner.y - forward * round_;
    let wrapped = clamp(dot(normal, fire.sun.xyz) * 0.5 + 0.5, 0.0, 1.0);
    let self_shade = exp(-max(ahead - 0.25, 0.0) * 1.7);
    let silver = pow(max(dot(forward, fire.sun.xyz), 0.0), 8.0) * (1.0 - alpha) * 0.9;
    let light = fire.sun_colour.xyz * FIRE_INV_PI * (wrapped * self_shade * 1.25 + silver) + fire.ambient.xyz;
    return vec4<f32>(in.colour_alpha.xyz * light * alpha, alpha);
}

struct EmberVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) corner: vec2<f32>,
    @location(1) @interpolate(flat) colour: vec3<f32>,
}

fn ember_at(index: u32, seed: f32, age: f32) -> vec3<f32> {
    let count = max(u32(hearths[index].up_count.w), 1u);
    let place = hearths[index].emitters[min(u32(dice(seed, 1.0) * f32(count)), count - 1u) * 2u];
    let rise = (1.3 + 1.9 * dice(seed, 2.0)) * age;
    let spin = dice(seed, 3.0) * 6.2831853 + age * (1.5 + 3.0 * dice(seed, 4.0));
    let sway = 0.08 + 0.24 * age;
    let q = place.xyz + vec3<f32>(cos(spin) * sway + (dice(seed, 5.0) - 0.5) * place.w * 1.6, rise, sin(spin * 1.13) * sway + (dice(seed, 6.0) - 0.5) * place.w * 1.6);
    let above = q.y - hearths[index].power_seed_below.z;
    return hearths[index].corner_cell.xyz
        + hearths[index].side_lean.xyz * (q.x + hearths[index].side_lean.w * above * 1.3)
        + hearths[index].up_count.xyz * q.y
        + hearths[index].other_lean.xyz * (q.z + hearths[index].other_lean.w * above * 1.3);
}

@vertex
fn vs_ember(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> EmberVarying {
    let index = instance / EMBERS;
    let slot = f32(instance % EMBERS);
    let turn = fire.eye_time.w / EMBER_LIFE_S + dice(slot, 8.0);
    let run = fract(turn);
    let age = run * EMBER_LIFE_S;
    let seed = slot + (floor(turn) % 128.0) * 0.37 + hearths[index].power_seed_below.y;
    let shown = unit_of(index) >= SMALL_UNIT && dice(seed, 7.0) < 0.45 + 0.3 * hearths[index].power_seed_below.x && run < 0.45 + 0.55 * dice(seed, 9.0);
    let head = fire.clip_from_world * vec4<f32>(ember_at(index, seed, age), 1.0);
    let tail = fire.clip_from_world * vec4<f32>(ember_at(index, seed, max(age - 0.035, 0.0)), 1.0);
    let corner = quad_corner(vertex);
    let screen = vec2<f32>(fire.right_width.w, fire.up_height.w);
    let head_px = head.xy / max(head.w, 0.01) * screen * 0.5;
    let tail_px = tail.xy / max(tail.w, 0.01) * screen * 0.5;
    let run_px = head_px - tail_px;
    let along = select(vec2<f32>(0.0, 1.0), run_px / max(length(run_px), 0.001), length(run_px) > 0.01);
    let wide = max(0.0055 * (0.6 + 0.8 * dice(seed, 10.0)) * fire.lens.z / max(head.w, 0.05), 2.0);
    let base = select(tail, head, corner.y > 0.0);
    let offset = (vec2<f32>(-along.y, along.x) * corner.x + along * corner.y) * wide;
    var out: EmberVarying;
    let place = vec4<f32>(base.xy + offset / screen * 2.0 * base.w, base.z, base.w);
    out.clip_position = select(vec4<f32>(0.0), place, shown && head.w > 0.05 && tail.w > 0.05);
    out.corner = corner;
    let thin = min(0.0055 * fire.lens.z / max(head.w, 0.05) * 0.5, 1.0);
    out.colour = flame_colour(0.8 - 0.55 * run) * 3.2 * (1.0 - run * run) * thin * (0.65 + 0.35 * sin(age * 31.0 + seed));
    return out;
}

@fragment
fn fs_ember(in: EmberVarying) -> @location(0) vec4<f32> {
    let behind = scene_distance(vec2<i32>(floor(in.clip_position.xy) * 2.0 + 1.0));
    if (1.0 / in.clip_position.w > behind) {
        discard;
    }
    let falloff = max(1.0 - dot(in.corner, in.corner), 0.0);
    return vec4<f32>(in.colour * falloff, min(falloff * in.colour.r * 0.5, 0.8));
}

@vertex
fn vs_whole(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(vertex & 1u) * 4.0 - 1.0, f32(vertex >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn world_at(pixel: vec2<i32>) -> vec3<f32> {
    return fire.eye_time.xyz + view_ray(vec2<f32>(pixel) + 0.5) * scene_distance(pixel);
}

fn shimmer(pixel: vec2<f32>, distance_: f32) -> vec2<f32> {
    let ray = view_ray(pixel);
    var bent = vec2<f32>(0.0);
    for (var n = 0u; n < fire.counts.x; n++) {
        if (unit_of(n) < SMALL_UNIT) {
            continue;
        }
        let up = hearths[n].up_count.xyz;
        let side = CELLS * hearths[n].corner_cell.w * 0.5;
        let foot = hearths[n].corner_cell.xyz + hearths[n].side_lean.xyz * side.x + hearths[n].other_lean.xyz * side.z + up * hearths[n].power_seed_below.z;
        let away = dot(foot - fire.eye_time.xyz, normalize(fire.forward_p22.xyz)) / length(fire.forward_p22.xyz);
        if (away < 0.5 || away > 60.0 || distance_ < away) {
            continue;
        }
        let arm_from = fire.eye_time.xyz + ray * away - foot;
        let height = dot(arm_from, up);
        let lean = hearths[n].side_lean.xyz * hearths[n].side_lean.w + hearths[n].other_lean.xyz * hearths[n].other_lean.w;
        let off = arm_from - up * height - lean * max(height, 0.0);
        let wide = 0.5 + 0.22 * max(height, 0.0);
        let mask = exp(-dot(off, off) / (wide * wide)) * smoothstep(0.2, 1.2, height) * (1.0 - smoothstep(2.5, 6.5, height)) * min(hearths[n].power_seed_below.x, 1.5);
        let at = vec3<f32>(dot(arm_from, normalize(fire.right_width.xyz)) * 5.0, height * 3.5 - fire.eye_time.w * 5.0, 9.0 + f32(n) * 17.0);
        bent += (vec2<f32>(swirl(at), swirl(at + 31.0)) - 0.5) * mask * 0.028 * fire.lens.z / away;
    }
    return bent;
}

fn upsampled(pixel: vec2<f32>, distance_: f32) -> vec4<f32> {
    let half_size = vec2<f32>(textureDimensions(vapour));
    var sum = vec4<f32>(0.0);
    var weights = 0.0;
    for (var n = 0u; n < 4u; n++) {
        let step = vec2<f32>(f32(n & 1u), f32(n >> 1u)) - 0.5;
        let theirs = scene_distance(vec2<i32>(floor(pixel + step * 2.0)));
        let apart = abs(theirs - distance_) / max(min(theirs, distance_), 0.05);
        let weight = 1.0 / (0.02 + apart);
        sum += textureSampleLevel(vapour, smooth_sampler, (pixel * 0.5 + step) / half_size, 0.0) * weight;
        weights += weight;
    }
    return sum / weights;
}

fn ground_normal(pixel: vec2<i32>, here: vec3<f32>) -> vec3<f32> {
    let right = world_at(pixel + vec2<i32>(1, 0)) - here;
    let left = here - world_at(pixel - vec2<i32>(1, 0));
    let down = world_at(pixel + vec2<i32>(0, 1)) - here;
    let above = here - world_at(pixel - vec2<i32>(0, 1));
    let x = select(left, right, dot(right, right) < dot(left, left));
    let y = select(above, down, dot(down, down) < dot(above, above));
    let normal = cross(y, x);
    return normal / max(length(normal), 0.0000000001);
}

@fragment
fn fs_composite(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(floor(position.xy));
    let distance_ = scene_distance(pixel);
    let size = vec2<f32>(fire.right_width.w, fire.up_height.w);
    let bent = shimmer(position.xy, distance_);
    var source = textureLoad(scene, pixel, 0);
    if (dot(bent, bent) > 0.0001) {
        source = textureSampleLevel(scene, smooth_sampler, clamp(position.xy + bent, vec2<f32>(0.5), size - 0.5) / size, 0.0);
    }
    var colour = source.rgb;
    if (distance_ < 900.0 && fire.counts.y > 0u) {
        let here = fire.eye_time.xyz + view_ray(position.xy) * distance_;
        var near = false;
        for (var n = 0u; n < fire.counts.y; n++) {
            let arm_from = fire.lights[n * 2u].xyz - here;
            near = near || dot(arm_from, arm_from) < fire.lights[n * 2u].w * fire.lights[n * 2u].w;
        }
        if (near) {
            let normal = ground_normal(pixel, here);
            let level = dot(colour, FIRE_LUMA);
            let trust = level / (level + 0.03);
            let albedo = clamp(mix(vec3<f32>(0.2, 0.19, 0.16), colour / max(level, 0.0001) * 0.19, trust), vec3<f32>(0.02), vec3<f32>(0.6));
            var sum = vec3<f32>(0.0);
            for (var n = 0u; n < fire.counts.y; n++) {
                let lamp = fire.lights[n * 2u];
                let arm_from = lamp.xyz - here;
                let squared = dot(arm_from, arm_from);
                let window = clamp(1.0 - squared * squared / pow(lamp.w, 4.0), 0.0, 1.0);
                let facing = clamp(dot(normal, arm_from / sqrt(max(squared, 0.0001))) * 0.6 + 0.4, 0.0, 1.0);
                sum += fire.lights[n * 2u + 1u].xyz * facing * window * window / (0.6 + squared * 0.4);
            }
            let day = dot(fire.sun_colour.xyz * FIRE_INV_PI + fire.ambient.xyz, FIRE_LUMA);
            let coal = clamp(source.a - 1.0, 0.0, 1.0);
            colour += albedo * sum * ((1.0 - 0.8 * coal) / ((1.0 + 1.2 * day) * (1.0 + dot(sum, FIRE_LUMA) / LIGHT_MOST)));
        }
    }
    let over = upsampled(position.xy, distance_);
    return vec4<f32>(colour * (1.0 - over.a) + over.rgb, min(source.a, 1.0));
}