struct MatterPiece {
    chunk_origin_phase: vec4<f32>,
    chunk_rotation: vec4<f32>,
    turn: vec4<f32>,
    local_scale: vec4<f32>,
    yaw_squash_variant_radius: vec4<f32>,
    tint_species_flags_char: vec4<u32>,
    pose0: vec4<f32>,
    pose1: vec4<f32>,
    pose2: vec4<f32>,
    root: vec4<f32>,
    omega_lag: vec4<f32>,
    pivot: vec4<f32>,
    shake: vec4<f32>,
    body0: vec4<f32>,
    body1: vec4<f32>,
    body2: vec4<f32>,
    foot_ring: vec4<f32>,
    grain_rays: vec4<f32>,
    face_bundle: vec4<f32>,
    late_grain: vec4<f32>,
    bark_seed: vec4<f32>,
    char_lo: vec4<f32>,
    char_reach: vec4<f32>,
}

@group(1) @binding(8) var<storage, read> matter_pieces: array<MatterPiece>;
@group(1) @binding(9) var<storage, read> matter_chars: array<u32>;

const MATTER_MOVING: u32 = 1u;
const MATTER_SHAKEN: u32 = 2u;
const MATTER_BURNT: u32 = 4u;
const CUT_UV_LIMIT: f32 = 8.0;
const CUT_UV: f32 = 16.0;
const CHAR_ACROSS: u32 = 8u;
const CHAR_LEVELS: u32 = 24u;
const CHAR_HEAD: u32 = 48u;
const CHAR_WORDS: u32 = 1584u;

fn matter_shaken(index: u32, world: vec3<f32>, height: f32) -> vec3<f32> {
    if ((matter_pieces[index].tint_species_flags_char.z & MATTER_SHAKEN) == 0u) {
        return world;
    }
    return world + matter_pieces[index].shake.xyz * min(height * height * 0.04, 1.6);
}

fn matter_trailing(index: u32, world: vec3<f32>, seed: f32) -> vec3<f32> {
    let arm = world - matter_pieces[index].pivot.xyz;
    let speed = cross(matter_pieces[index].omega_lag.xyz, arm);
    let pace = length(speed);
    let flutter = sin(matter_pieces[index].pivot.w * 23.0 + seed * 6.2831853) * 0.035 * min(pace, 4.0);
    let bend = 1.0 / (1.0 + pace * matter_pieces[index].omega_lag.w * 0.8);
    return world - speed * matter_pieces[index].omega_lag.w * bend + normalize(arm + vec3<f32>(0.001)) * flutter;
}

fn matter_posed(index: u32, world: vec3<f32>) -> vec3<f32> {
    if ((matter_pieces[index].tint_species_flags_char.z & MATTER_MOVING) == 0u) {
        return world;
    }
    let arm_from = world - matter_pieces[index].root.xyz;
    return vec3<f32>(
        dot(matter_pieces[index].pose0.xyz, arm_from) + matter_pieces[index].pose0.w,
        dot(matter_pieces[index].pose1.xyz, arm_from) + matter_pieces[index].pose1.w,
        dot(matter_pieces[index].pose2.xyz, arm_from) + matter_pieces[index].pose2.w,
    );
}

fn matter_turned(index: u32, normal: vec3<f32>) -> vec3<f32> {
    if ((matter_pieces[index].tint_species_flags_char.z & MATTER_MOVING) == 0u) {
        return normal;
    }
    return vec3<f32>(dot(matter_pieces[index].pose0.xyz, normal), dot(matter_pieces[index].pose1.xyz, normal), dot(matter_pieces[index].pose2.xyz, normal));
}

fn matter_steady(index: u32, up: vec3<f32>) -> f32 {
    return clamp(dot(matter_turned(index, up), up) * 3.0 - 2.0, 0.0, 1.0);
}

fn matter_body(index: u32, mould: vec3<f32>) -> vec3<f32> {
    let p = vec4<f32>(mould, 1.0);
    return vec3<f32>(dot(matter_pieces[index].body0, p), dot(matter_pieces[index].body1, p), dot(matter_pieces[index].body2, p));
}

fn matter_body_direction(index: u32, mould: vec3<f32>) -> vec3<f32> {
    let d = vec3<f32>(dot(matter_pieces[index].body0.xyz, mould), dot(matter_pieces[index].body1.xyz, mould), dot(matter_pieces[index].body2.xyz, mould));
    return d / max(length(d), 0.000001);
}

struct Burnt {
    amount: f32,
    heat: f32,
}

fn matter_char_middle(base: u32, level: u32) -> vec2<f32> {
    return vec2<f32>(bitcast<f32>(matter_chars[base + level * 2u]), bitcast<f32>(matter_chars[base + level * 2u + 1u]));
}

fn matter_burnt(index: u32, body: vec3<f32>) -> Burnt {
    let base = matter_pieces[index].tint_species_flags_char.w * CHAR_WORDS;
    let lo = matter_pieces[index].char_lo.xyz;
    let reach = matter_pieces[index].char_reach.xyz;
    let level = clamp((body.y - lo.y) / reach.y - 0.5, 0.0, f32(CHAR_LEVELS) - 1.001);
    let j = u32(level);
    let middle = mix(matter_char_middle(base, j), matter_char_middle(base, j + 1u), level - f32(j));
    let away = body.xz - middle;
    let across = sign(away) * sqrt(min(abs(away) / reach.xz, vec2<f32>(1.0)));
    let side = clamp((across + 1.0) * 0.5 * f32(CHAR_ACROSS) - 0.5, vec2<f32>(0.0), vec2<f32>(f32(CHAR_ACROSS) - 1.001));
    let at = vec3<f32>(side.x, level, side.y);
    let first = vec3<u32>(at);
    let part = at - vec3<f32>(first);
    var sum = vec2<f32>(0.0);
    for (var n = 0u; n < 8u; n++) {
        let step = vec3<u32>(n & 1u, (n >> 1u) & 1u, n >> 2u);
        let cell = first + step;
        let word = matter_chars[base + CHAR_HEAD + cell.x + CHAR_ACROSS * (cell.y + CHAR_LEVELS * cell.z)];
        let share = mix(1.0 - part, part, vec3<f32>(step));
        sum += vec2<f32>(f32(word & 0xffffu), f32(word >> 16u)) * (share.x * share.y * share.z);
    }
    return Burnt(min(sum.x / 255.0 * 1.2, 1.0), clamp(sum.y / 1600.0, 0.0, 1.0));
}

fn matter_charred(albedo: vec3<f32>, body: vec3<f32>, burnt: Burnt, foot: f32) -> vec3<f32> {
    let q = body * 0.001;
    let near = 1.0 - smoothstep(6.0, 40.0, foot);
    let amount = smoothstep(0.0, 0.42, burnt.amount * 2.1 - 0.22 * matter_noise(q * vec3<f32>(11.0, 5.0, 11.0)));
    let warp = vec2<f32>(matter_noise(q * 9.0), matter_noise(q * 9.0 + 13.0)) * 1.7;
    let across = fract(q.y * 19.0 + warp.x);
    let down = fract((q.x + q.z) * 27.0 + warp.y + floor(q.y * 19.0 + warp.x) * 0.37);
    let plates = smoothstep(0.02, 0.16, min(across, 1.0 - across)) * smoothstep(0.02, 0.14, min(down, 1.0 - down));
    let ash = smoothstep(0.62, 0.9, matter_noise(q * 17.0 + 7.0)) * smoothstep(0.6, 0.97, burnt.amount);
    let coal = mix(vec3<f32>(0.012, 0.010, 0.010), vec3<f32>(0.24, 0.23, 0.22), ash) * mix(0.8, 0.45 + 0.75 * plates, near);
    let scorched = mix(albedo, albedo * vec3<f32>(0.5, 0.36, 0.26), smoothstep(0.0, 0.35, amount));
    return mix(scorched, coal, smoothstep(0.22, 0.7, amount));
}

fn matter_ember(body: vec3<f32>, burnt: Burnt, time: f32) -> vec3<f32> {
    let q = body * 0.001;
    let warp = vec2<f32>(matter_noise(q * 9.0), matter_noise(q * 9.0 + 13.0)) * 1.7;
    let across = fract(q.y * 19.0 + warp.x);
    let down = fract((q.x + q.z) * 27.0 + warp.y + floor(q.y * 19.0 + warp.x) * 0.37);
    let seam = 1.0 - smoothstep(0.03, 0.2, min(across, 1.0 - across)) * smoothstep(0.03, 0.18, min(down, 1.0 - down));
    let breath = 0.65 + 0.35 * matter_noise(q * 6.0 + vec3<f32>(0.0, -time * 0.5, time * 0.375));
    let patches = smoothstep(0.35, 0.7, matter_noise(q * 4.5 + 3.0));
    let glow = smoothstep(0.28, 0.85, burnt.heat) * smoothstep(0.12, 0.5, burnt.amount) * (seam * 0.85 + 0.15 * patches) * breath * (0.35 + 0.65 * patches);
    return mix(vec3<f32>(0.9, 0.09, 0.005), vec3<f32>(3.2, 1.05, 0.16), smoothstep(0.35, 0.95, glow)) * glow * 1.6;
}

struct CutLook {
    albedo: vec3<f32>,
    relief: f32,
}

fn matter_wood(index: u32, body: vec3<f32>, normal: vec3<f32>, depth: f32, foot: f32) -> CutLook {
    let grain = matter_pieces[index].grain_rays.xyz;
    let arm_from = body - matter_pieces[index].foot_ring.xyz;
    let along = dot(arm_from, grain);
    let out = arm_from - grain * along;
    let side = normalize(cross(grain, vec3<f32>(0.31, 0.17, 0.93)));
    let other = cross(grain, side);
    let flat_ = vec2<f32>(dot(out, side), dot(out, other));
    let p = vec3<f32>(flat_.x, along, flat_.y);
    let face = matter_pieces[index].face_bundle.xyz;
    let late = matter_pieces[index].late_grain.xyz;
    let bark = matter_pieces[index].bark_seed.xyz;
    let ring = matter_pieces[index].foot_ring.w;
    let rays = matter_pieces[index].grain_rays.w;
    let bundle = matter_pieces[index].face_bundle.w;
    let radius = max(matter_pieces[index].yaw_squash_variant_radius.w, 30.0);
    let end_on = abs(dot(normal, grain));
    let fine = 1.0 - smoothstep(2.0, 9.0, foot);
    let mid = 1.0 - smoothstep(6.0, 24.0, foot);
    let rad = length(flat_);
    let angle = atan2(flat_.y, flat_.x);
    let warp = matter_noise(vec3<f32>(flat_ * 0.022, along * 0.004));
    var color = face;
    if (ring > 0.0) {
        let band = fract((rad + warp * ring * 0.9) / ring);
        let dark = smoothstep(0.52, 0.86, band) * (1.0 - smoothstep(0.9, 0.99, band));
        color = mix(color, late, mix(0.3, dark, mid));
        color = mix(color, color * vec3<f32>(0.72, 0.6, 0.52), 1.0 - smoothstep(radius * 0.3, radius * 0.5, rad));
    }
    if (rays > 0.0) {
        let ray = matter_noise(vec3<f32>(angle * rays * 0.42, rad * 0.012, along * 0.02));
        color = mix(color, face * 1.22, smoothstep(0.68, 0.8, ray) * fine * (0.35 + 0.65 * end_on));
    }
    if (bundle > 0.0) {
        let dots = matter_noise(vec3<f32>(p.x * 0.15, p.y * 0.0035, p.z * 0.15 + warp * 2.0));
        let shown = mix(0.2, 1.0, smoothstep(0.72, 0.94, end_on));
        let outer = smoothstep(0.25, 0.9, rad / radius);
        color = mix(face * 1.18, face * 0.82, smoothstep(0.35, 1.0, rad / radius));
        color = mix(color, late * 0.8, mix(0.12, smoothstep(0.64, 0.82, dots) * 0.55 * shown, mid) * mix(0.35, 1.0, outer) * bundle);
        color = mix(color, face * 1.22, smoothstep(0.55, 0.62, dots) * (1.0 - smoothstep(0.62, 0.68, dots)) * fine * 0.35 * shown);
    }
    let streak = matter_noise(vec3<f32>(p.x * 0.2, p.y * 0.0028, p.z * 0.2));
    let hair = matter_noise(vec3<f32>(p.x * 0.45, p.y * 0.01, p.z * 0.45) + 3.0);
    let tuft = matter_noise(vec3<f32>(p.x * 0.065, p.y * 0.008, p.z * 0.065) + 7.0);
    color *= mix(1.0, 0.8 + 0.4 * streak, fine) * mix(1.0, 0.9 + 0.2 * tuft, mid) * mix(1.0, 0.9 + 0.2 * hair, 1.0 - smoothstep(1.0, 2.6, foot));
    let long_ = matter_noise(vec3<f32>(p.x * 0.055 + warp * 1.6, p.y * 0.0026, p.z * 0.055));
    color *= mix(1.0, 0.72 + 0.56 * long_, 1.0 - end_on);
    let torn = 1.0 - smoothstep(0.012, 0.04, abs(matter_noise(vec3<f32>(p.x * 0.075, p.y * 0.004, p.z * 0.075) + 47.0) - 0.5));
    color = mix(color, late * 0.62, torn * 0.2 * mid * (1.0 - end_on));
    let inward = depth + (matter_noise(p * 0.05) - 0.5) * 9.0;
    color = mix(color, face * 1.16, (1.0 - smoothstep(24.0, 34.0, inward)) * smoothstep(15.0, 21.0, inward));
    let skin = bark * (0.55 + 0.9 * matter_noise(vec3<f32>(p.x * 0.11, p.y * 0.05, p.z * 0.11)));
    color = mix(color, skin, 1.0 - smoothstep(9.0, 15.0, inward));
    return CutLook(color, 0.8 * (1.0 - smoothstep(3.0, 14.0, foot)));
}

fn matter_stone(index: u32, body: vec3<f32>, skin: vec3<f32>, depth: f32, foot: f32) -> CutLook {
    let face = matter_pieces[index].face_bundle.xyz;
    let late = matter_pieces[index].late_grain.xyz;
    let grain = matter_pieces[index].late_grain.w;
    let fine = 1.0 - smoothstep(2.0, 9.0, foot);
    let mid = 1.0 - smoothstep(8.0, 30.0, foot);
    let size = mix(0.34, 0.12, grain);
    let crystal = matter_noise(body * size);
    let second = matter_noise(body * size * 0.61 + 19.0);
    let cloud = matter_noise(body * 0.012 + 5.0);
    let brightness = dot(skin, vec3<f32>(0.2126, 0.7152, 0.0722));
    let tone = face * (brightness * 1.18 / max(dot(face, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.02));
    var color = mix(tone, skin, 0.35) * (0.9 + 0.3 * cloud);
    color = mix(color, late * (brightness * 1.4), smoothstep(0.62, 0.78, crystal) * mid * (0.3 + 0.5 * grain));
    color = mix(color, vec3<f32>(brightness * 1.55), smoothstep(0.72, 0.86, second) * fine * 0.6 * grain);
    let vein = 1.0 - smoothstep(0.006, 0.02, abs(matter_noise(body * 0.0045) - 0.5));
    color = mix(color, tone * 1.3, vein * 0.4 * grain);
    color = mix(color, skin * 0.85, 1.0 - smoothstep(6.0, 26.0, depth + (cloud - 0.5) * 16.0));
    return CutLook(color, 0.55 * (1.0 - smoothstep(3.0, 18.0, foot)));
}

fn matter_relief(body: vec3<f32>, grain: vec3<f32>, wood: bool) -> vec3<f32> {
    let along = dot(body, grain);
    let q = select(body * 0.085, (body - grain * along) * 0.24 + grain * along * 0.014, wood);
    return vec3<f32>(matter_noise(q + 3.0), matter_noise(q + 11.0), matter_noise(q + 23.0)) - 0.5;
}
