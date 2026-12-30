struct Fleck {
    at_birth: vec4<f32>,
    velocity_size: vec4<f32>,
    up_floor: vec4<f32>,
    colour_kind: vec4<f32>,
    seed_life_spin: vec4<f32>,
}

struct FleckClock {
    seconds: f32,
    reserved0: f32,
    reserved1: f32,
    reserved2: f32,
}

@group(1) @binding(8) var<storage, read> flecks: array<Fleck>;
@group(1) @binding(9) var<uniform> fleck_clock: FleckClock;

struct FleckVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) colour: vec3<f32>,
    @location(2) grain: vec3<f32>,
    @location(3) @interpolate(flat) shade: f32,
}

const FLECK_WRAP_S: f32 = 4096.0;
const FLECK_GRAVITY: f32 = 9.81;
const FLECK_BOUNCES: i32 = 4;
const SAND_FLECK_OPACITY: f32 = 0.5;
const BOX_INDEX: array<u32, 36> = array<u32, 36>(0u, 2u, 1u, 1u, 2u, 3u, 4u, 5u, 6u, 5u, 7u, 6u, 0u, 1u, 4u, 1u, 5u, 4u, 2u, 6u, 3u, 3u, 6u, 7u, 0u, 4u, 2u, 2u, 4u, 6u, 1u, 3u, 5u, 3u, 7u, 5u);

fn fleck_dice(seed: f32, n: f32) -> f32 {
    return fract(sin(seed * 91.7 + n * 12.9898) * 43758.547);
}

fn fleck_turn(axis: vec3<f32>, angle: f32, v: vec3<f32>) -> vec3<f32> {
    let c = cos(angle);
    return v * c + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - c);
}

fn fleck_proportions(kind: f32) -> vec3<f32> {
    if (kind < 0.5) { return vec3<f32>(0.5, 0.16, 0.85); }
    if (kind < 1.5) { return vec3<f32>(0.75, 0.10, 1.0); }
    if (kind < 2.5) { return vec3<f32>(0.10, 0.07, 1.25); }
    if (kind < 3.5) { return vec3<f32>(0.8, 0.42, 1.0); }
    if (kind > 5.5) { return vec3<f32>(0.3, 0.03, 1.7); }
    return vec3<f32>(0.9, 0.8, 1.0);
}

fn fleck_taper(kind: f32) -> f32 {
    if (kind < 0.5) { return 0.45; }
    if (kind < 1.5) { return 0.8; }
    if (kind < 2.5) { return 0.15; }
    if (kind < 3.5) { return 0.35; }
    if (kind > 5.5) { return 0.1; }
    return 0.8;
}

@vertex
fn vs_fleck(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> FleckVarying {
    let fleck = flecks[instance];
    let seed = fleck.seed_life_spin.x;
    let life = fleck.seed_life_spin.y;
    let kind = fleck.colour_kind.w;
    let up = fleck.up_floor.xyz;
    var age = fleck_clock.seconds - fleck.at_birth.w;
    age += select(0.0, FLECK_WRAP_S, age < -FLECK_WRAP_S * 0.5);
    let shown = age >= 0.0 && age < life;
    age = max(age, 0.0);
    let proportions = fleck_proportions(kind);
    let size = fleck.velocity_size.w;
    let rest = size * proportions.y * 0.5;
    let light = (kind > 0.5 && kind < 1.5) || kind > 5.5;
    let drag = select(0.35, 2.4, light);
    var rise = dot(fleck.velocity_size.xyz, up);
    let level = fleck.velocity_size.xyz - up * rise;
    var height = max(fleck.up_floor.w, rest);
    var glide = 0.0;
    var pace = 1.0;
    var spun = 0.0;
    var left = age;
    var landed = 0.0;
    let pull = select(FLECK_GRAVITY, 3.4, light);
    let bouncy = select(0.22, 0.38, kind > 2.5);
    let give = select(bouncy, 0.0, kind > 4.5) * (0.7 + 0.6 * fleck_dice(seed, 3.0));
    for (var bounce = 0; bounce < FLECK_BOUNCES; bounce++) {
        let fall = (rise + sqrt(max(rise * rise + 2.0 * pull * (height - rest), 0.0))) / pull;
        let step = min(left, fall);
        glide += pace * (1.0 - exp(-drag * step)) / drag;
        spun += pace * step;
        if (left <= fall) {
            height = height + rise * left - 0.5 * pull * left * left;
            left = 0.0;
            break;
        }
        left -= fall;
        rise = give * (pull * fall - rise);
        height = rest;
        pace *= 0.45;
        landed += 1.0;
        if (rise < 0.25) {
            break;
        }
    }
    let settled = left > 0.0;
    if (settled) {
        height = rest;
    }
    let axis = normalize(vec3<f32>(fleck_dice(seed, 5.0), fleck_dice(seed, 6.0), fleck_dice(seed, 7.0)) - 0.5 + vec3<f32>(0.01, 0.0, 0.0));
    let tumble = spun * fleck.seed_life_spin.z;
    let flat_ = clamp(landed / 3.0 + select(0.0, 1.0, settled), 0.0, 1.0);
    var corners = BOX_INDEX;
    let corner_index = corners[vertex];
    let sign_ = vec3<f32>(f32(corner_index & 1u), f32((corner_index >> 1u) & 1u), f32(corner_index >> 2u)) - 0.5;
    let ragged = 0.55 + 0.75 * vec3<f32>(fleck_dice(seed, f32(corner_index) + 11.0), fleck_dice(seed, f32(corner_index) + 23.0), fleck_dice(seed, f32(corner_index) + 37.0));
    let fade = 1.0 - smoothstep(life - 1.6, life, age);
    let taper = select(1.0, fleck_taper(kind), sign_.z > 0.0);
    let local = sign_ * proportions * ragged * size * vec3<f32>(taper, taper, 1.0);
    let side = normalize(cross(up, vec3<f32>(0.31, 0.17, 0.93)));
    let ahead = cross(side, up);
    let heading = fleck_dice(seed, 9.0) * 6.2831853;
    let lying = fleck_turn(vec3<f32>(0.0, 1.0, 0.0), heading, local);
    let grounded = side * lying.x + up * lying.y + ahead * lying.z;
    let flying = fleck_turn(axis, tumble, local);
    let turned = mix(flying, grounded, flat_ * flat_);
    let centre = fleck.at_birth.xyz + level * glide + up * (height - max(fleck.up_floor.w, rest) - (1.0 - fade) * size);
    let world = centre + turned * mix(0.6, 1.0, fade);
    var out: FleckVarying;
    out.clip_position = select(vec4<f32>(0.0, 0.0, 0.0, 0.0), view.clip_from_world * vec4<f32>(world, 1.0), shown);
    out.world = world;
    out.shade = matter_shade(fleck.at_birth.xyz);
    out.colour = fleck.colour_kind.xyz;
    out.grain = vec3<f32>(local.x * 900.0, local.y * 900.0, local.z * 60.0) + seed * 31.0;
    return out;
}

fn fleck_colour(in: FleckVarying) -> vec3<f32> {
    let facet = cross(dpdy(in.world), dpdx(in.world));
    var normal = facet / max(length(facet), 0.0000000001);
    normal *= select(-1.0, 1.0, dot(normal, view.eye - in.world) >= 0.0);
    let i = floor(in.grain);
    let streak = fract(sin(dot(i, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.547);
    return matter_veiled(matter_lit(in.colour * (0.78 + 0.44 * streak), normal, 0.0, in.shade), in.clip_position);
}

@fragment
fn fs_fleck(in: FleckVarying) -> @location(0) vec4<f32> {
    return vec4<f32>(fleck_colour(in), 1.0);
}

@fragment
fn fs_sand_fleck(in: FleckVarying) -> @location(0) vec4<f32> {
    return vec4<f32>(fleck_colour(in), SAND_FLECK_OPACITY);
}
