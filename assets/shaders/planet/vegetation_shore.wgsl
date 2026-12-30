struct ShoreVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct ShoreVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) local_position: vec3<f32>,
    @location(3) @interpolate(flat) look: vec4<f32>,
    @location(4) @interpolate(flat) soaked: f32,
}

const SHORE_FROND: u32 = 1u;
const SHORE_LEAF: u32 = 2u;
const SHORE_SCRUB: u32 = 3u;
const SHORE_BLADE: u32 = 4u;
const SHORE_BLOOM: u32 = 5u;
const SHORE_NUT: u32 = 6u;
const SHORE_DRY: u32 = 7u;
const SHORE_FIBRE: u32 = 8u;
const SHORE_MAT: u32 = 9u;
const SHORE_WEED: u32 = 10u;
const SHORE_SHELL: u32 = 11u;
const SHORE_DRIFT: u32 = 12u;
const SHORE_SPLIT: u32 = 13u;
const SHORE_TONE_STRIDE: f32 = 64.0;
const SHORE_TONE_STEPS: f32 = 10.0;
const SHORE_FLUTTER_M: f32 = 0.05;
const SHORE_CONTACT_LIFT_M: f32 = 0.22;
const SHORE_CONTACT_STRENGTH: f32 = 0.52;
const SHORE_SPLASH_M: vec2<f32> = vec2<f32>(0.35, 1.15);
const KELP_DARK: vec3<f32> = vec3<f32>(0.085, 0.064, 0.02);
const KELP_LIGHT: vec3<f32> = vec3<f32>(0.235, 0.165, 0.048);
const KELP_EDGE: vec3<f32> = vec3<f32>(0.36, 0.26, 0.075);
const KELP_SHINE: f32 = 0.14;
const MAT_GAPS_RIM: f32 = 0.68;
const MAT_GAPS_CORE: f32 = 0.52;
const MAT_CORE_V: f32 = 0.8;
const SHELL_SHINE: f32 = 0.35;

fn shore_kind(uv: vec2<f32>) -> u32 {
    return u32(floor((uv.x + 0.5) * 0.5));
}

fn shore_flutters(kind: u32) -> f32 {
    if (kind == SHORE_FROND || kind == SHORE_DRY) {
        return 1.0;
    }
    return select(0.0, 0.45, kind >= SHORE_LEAF && kind <= SHORE_BLOOM);
}

fn shore_place(vertex: ShoreVertex, far: bool) -> ShoreVarying {
    let index = visible_index(vertex.instance_index);
    let plant = rocks[index];
    let chunk = chunk_of(plant.chunk);
    let rotation = quat_mul(chunk.rotation, plant.rotation);
    let packed = lean_of(index);
    let lean = air_unpack_lean(packed);
    let base = chunk.origin + quat_rotate(chunk.rotation, plant.local_position);
    let kind = shore_kind(vertex.uv);
    let along = fract(vertex.uv.y / SHORE_TONE_STRIDE) * SHORE_TONE_STRIDE;
    let own = vertex.position * plant.scale;
    let phase = view.tree_sway_phase * 4.0 + plant.variant * 6.2831853 + dot(vertex.position, vec3<f32>(5.1, 2.3, 4.4));
    let blown = shore_flutters(kind) * min(1.0, length(lean) * 5.0) * min(along, 1.0) * SHORE_FLUTTER_M;
    let flutter = vec3<f32>(sin(phase), 0.8 * cos(phase * 1.5), sin(phase * 0.5 + 0.7)) * blown;
    let shore = plant.kind - SHORE_BASE;
    let band = SHORE_BANDS[shore];
    var bent = vec3<f32>(0.0);
    if (band.z > 0.0) {
        bent = quat_rotate(chunk.rotation, air_leaned(lean, own.y));
    }
    let world = base + quat_rotate(rotation, own + flutter) + bent;
    let distance = length(base - view.eye);
    let tiered = band.w >= 0.0;
    let near_share = clamp((band.x - distance) / BAND_FADE_M, 0.0, 1.0);
    let out_share = clamp((band.y - distance) / (band.y * FAR_FADE_SHARE), 0.0, 1.0);
    let low = select(0.0, near_share, far);
    let high = select(out_share, near_share, tiered && !far);
    let height = length(base - air.centre) - air.radius_m;

    var out: ShoreVarying;
    out.clip_position = view.clip_from_world * vec4<f32>(world, 1.0);
    out.uv = vertex.uv;
    out.world_normal = quat_rotate(rotation, vertex.normal);
    out.local_position = vertex.position;
    out.look = vec4<f32>(air_unpack_shade(packed), low, high, 0.84 + 0.3 * fract(plant.variant * 7.31));
    out.soaked = 1.0 - smoothstep(SHORE_SPLASH_M.x, SHORE_SPLASH_M.y, height);
    return out;
}

@vertex
fn vs_shore(vertex: ShoreVertex) -> ShoreVarying {
    return shore_place(vertex, false);
}

@vertex
fn vs_shore_far(vertex: ShoreVertex) -> ShoreVarying {
    return shore_place(vertex, true);
}

fn shore_noise(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715))));
}

fn shore_ring(along: f32, wide: f32) -> f32 {
    let part = abs(fract(along) - 0.5) * 2.0;
    return mix(smoothstep(0.55, 0.95, part), 0.25, clamp(wide * 1.6, 0.0, 1.0));
}

fn shore_veins(u: f32, v: f32, count: f32, wide: f32) -> f32 {
    let side = abs(u - 0.5) * 2.0;
    let rib = 1.0 - smoothstep(0.0, 0.09, side);
    let vein = smoothstep(0.7, 1.0, abs(fract((v - side * 0.35) * count) - 0.5) * 2.0);
    return max(rib, vein * 0.55 * (1.0 - clamp(wide * count * 1.4, 0.0, 1.0)));
}

fn kelp_strands(place: vec3<f32>) -> f32 {
    let drift = rock_noise(vec3<f32>(place.x * 5.0, 0.0, place.z * 5.0));
    return rock_noise(vec3<f32>(place.x * 6.0, 7.0, place.z * 38.0 + (drift - 0.5) * 9.0));
}

fn kelp_thin(u: f32) -> f32 {
    return smoothstep(0.45, 1.0, abs(u - 0.5) * 2.0);
}

fn shore_albedo(kind: u32, u: f32, v: f32, place: vec3<f32>, wide: f32) -> vec3<f32> {
    switch kind {
        case SHORE_FROND: {
            let rib = 1.0 - smoothstep(0.0, 0.05, abs(u - 0.5));
            return mix(mix(vec3<f32>(0.075, 0.15, 0.03), vec3<f32>(0.19, 0.29, 0.06), v), vec3<f32>(0.34, 0.36, 0.12), rib * 0.7);
        }
        case SHORE_LEAF: {
            return mix(mix(vec3<f32>(0.045, 0.12, 0.028), vec3<f32>(0.11, 0.24, 0.045), v), vec3<f32>(0.25, 0.36, 0.11), shore_veins(u, v, 9.0, wide) * 0.55);
        }
        case SHORE_SCRUB: {
            return mix(mix(vec3<f32>(0.075, 0.13, 0.045), vec3<f32>(0.17, 0.25, 0.085), v), vec3<f32>(0.3, 0.36, 0.16), shore_veins(u, v, 5.0, wide) * 0.4);
        }
        case SHORE_BLADE: {
            return mix(vec3<f32>(0.13, 0.15, 0.055), vec3<f32>(0.42, 0.38, 0.17), v * v);
        }
        case SHORE_BLOOM: {
            return mix(vec3<f32>(0.24, 0.25, 0.1), vec3<f32>(0.62, 0.52, 0.31), v);
        }
        case SHORE_NUT: {
            return mix(vec3<f32>(0.16, 0.17, 0.05), vec3<f32>(0.27, 0.19, 0.08), rock_noise(place * 160.0));
        }
        case SHORE_DRY: {
            return mix(vec3<f32>(0.25, 0.17, 0.085), vec3<f32>(0.43, 0.31, 0.16), v);
        }
        case SHORE_FIBRE: {
            return mix(vec3<f32>(0.17, 0.11, 0.055), vec3<f32>(0.31, 0.24, 0.12), abs(fract(u * 7.0) - 0.5) * 2.0);
        }
        case SHORE_WEED: {
            let body = mix(KELP_DARK, KELP_LIGHT, rock_noise(place * 31.0) * (0.5 + 0.5 * v));
            return mix(body, KELP_EDGE, kelp_thin(u) * 0.6);
        }
        case SHORE_MAT: {
            return mix(KELP_DARK, KELP_LIGHT, 0.35 + 0.45 * v);
        }
        case SHORE_SHELL: {
            let band = 0.5 + 0.5 * sin(v * 31.0);
            return mix(vec3<f32>(0.74, 0.64, 0.52), vec3<f32>(0.56, 0.31, 0.2), band * 0.42 * (1.0 - clamp(wide * 12.0, 0.0, 1.0)));
        }
        case SHORE_DRIFT: {
            let grain = rock_noise(vec3<f32>(u * 34.0, v * 3.0, 0.0));
            return mix(vec3<f32>(0.2, 0.165, 0.125), vec3<f32>(0.47, 0.42, 0.35), grain);
        }
        case SHORE_SPLIT: {
            return vec3<f32>(0.36, 0.25, 0.14);
        }
        default: {
            let ring = shore_ring(v * 1.7, wide * 1.7);
            return mix(vec3<f32>(0.29, 0.235, 0.17), vec3<f32>(0.115, 0.088, 0.062), ring) * (0.82 + 0.36 * rock_noise(place * 70.0));
        }
    }
}

fn litter_albedo(share: f32) -> vec3<f32> {
    return mix(vec3<f32>(0.127, 0.052, 0.018), vec3<f32>(0.5, 0.28, 0.075), share);
}

fn shore_through(kind: u32) -> f32 {
    if (kind == SHORE_FROND || kind == SHORE_LEAF || kind == SHORE_SCRUB || kind == SHORE_BLADE) {
        return 0.55;
    }
    return select(0.0, 0.3, kind == SHORE_DRY || kind == SHORE_BLOOM);
}

fn shore_fragment(in: ShoreVarying, front_facing: bool, litter: bool) -> vec4<f32> {
    let kind = shore_kind(in.uv);
    let u = in.uv.x - 2.0 * f32(kind);
    let tone = floor((in.uv.y + 0.5) / SHORE_TONE_STRIDE);
    let v = max(in.uv.y - tone * SHORE_TONE_STRIDE, 0.0);
    let wide = fwidth(in.uv.y);
    let noise = shore_noise(in.clip_position.xy);
    if (noise < in.look.y || noise >= in.look.z) {
        discard;
    }
    let is_mat = kind == SHORE_MAT;
    let is_kelp = is_mat || kind == SHORE_WEED;
    var strands = 1.0;
    if (is_mat) {
        strands = kelp_strands(in.local_position);
        if (strands < mix(MAT_GAPS_RIM, MAT_GAPS_CORE, smoothstep(0.0, MAT_CORE_V, v))) {
            discard;
        }
    }
    let shade = tone / SHORE_TONE_STEPS * mix(0.4, 1.0, strands);
    var albedo = shore_albedo(kind, u, v, in.local_position, wide) * shade * in.look.w;
    if (litter) {
        albedo = litter_albedo(clamp(shade - 0.3, 0.0, 1.0)) * (0.75 + 0.5 * v);
    }
    albedo = albedo * mix(1.0, 1.0 - AIR_WET_DARKENING, select(in.soaked, 0.0, is_kelp));
    let facing = normalize(in.world_normal + vec3<f32>(0.0, 1e-6, 0.0));
    let normal = facing * select(-1.0, 1.0, front_facing);
    plant_sun = in.look.x * mix(0.72, 1.0, clamp(v, 0.0, 1.0));
    plant_through = shore_through(kind);
    if (is_mat) {
        plant_sun = in.look.x * mix(0.3, 1.0, smoothstep(0.0, 0.6, v));
    } else if (is_kelp) {
        plant_through = mix(0.35, 1.0, kelp_thin(u));
    }
    var colour = light_surface(albedo, normal);
    if (is_kelp || kind == SHORE_SHELL) {
        let eye = -normalize((view.world_from_view * vec4<f32>(0.0, 0.0, -1.0, 0.0)).xyz);
        let glint = pow(max(dot(normal, normalize(eye + light.sun_direction)), 0.0), 48.0);
        colour = colour + light_surface(vec3<f32>(0.5), light.sun_direction) * (glint * select(SHELL_SHINE, KELP_SHINE * strands, is_kelp) * max(in.soaked, air.wetness * 0.6) * in.look.x);
    }
    return vec4<f32>(plant_veiled(colour, in.clip_position), 1.0);
}

@fragment
fn fs_shore(in: ShoreVarying, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return shore_fragment(in, front_facing, false);
}

@fragment
fn fs_shore_litter(in: ShoreVarying, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return shore_fragment(in, front_facing, true);
}

@vertex
fn vs_contact(vertex: ShoreVertex) -> ShoreVarying {
    var out = shore_place(vertex, false);
    out.clip_position.z = out.clip_position.z * (1.0 + SHORE_CONTACT_LIFT_M / max(out.clip_position.w, SHORE_CONTACT_LIFT_M));
    return out;
}

@fragment
fn fs_contact(in: ShoreVarying) -> @location(0) vec4<f32> {
    let reach = clamp(length(in.local_position.xz), 0.0, 1.0);
    let core = (1.0 - reach) * (1.0 - reach) * (1.0 + 2.0 * reach);
    let veil = air_veil_share(1.0 / max(in.clip_position.w, 1e-6));
    let shade = 1.0 - SHORE_CONTACT_STRENGTH * core * in.look.z * (1.0 - veil);
    return vec4<f32>(vec3<f32>(shade), 1.0);
}
