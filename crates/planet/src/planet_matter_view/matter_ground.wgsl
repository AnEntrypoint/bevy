struct GroundMark {
    centre_seed: vec4<f32>,
    along_half: vec4<f32>,
    across_half: vec4<f32>,
    up_scorch: vec4<f32>,
    shades_radius_reach: vec4<f32>,
    posts: array<vec4<f32>, 21>,
}

@group(1) @binding(8) var<storage, read> ground_marks: array<GroundMark>;

struct GroundVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) spread: vec2<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) world: vec3<f32>,
    @location(3) @interpolate(flat) mark: u32,
    @location(4) @interpolate(flat) shade: f32,
}

const MARK_SIDE: u32 = 9u;
const MARK_LIFT_M: f32 = 0.12;
const MARK_FADE_M: vec2<f32> = vec2<f32>(44.0, 58.0);

fn mark_post(mark: u32, x: i32, z: i32) -> f32 {
    let last = i32(MARK_SIDE) - 1;
    let at = u32(clamp(z, 0, last)) * MARK_SIDE + u32(clamp(x, 0, last));
    return ground_marks[mark].posts[at / 4u][at % 4u];
}

@vertex
fn vs_ground(@builtin(vertex_index) vertex: u32, @builtin(instance_index) mark: u32) -> GroundVarying {
    let quads = MARK_SIDE - 1u;
    let quad = vertex / 6u;
    let corner = vertex % 6u;
    let x = i32(quad % quads + select(0u, 1u, corner == 1u || corner == 2u || corner == 4u));
    let z = i32(quad / quads + select(0u, 1u, corner == 2u || corner == 4u || corner == 5u));
    let half_size = vec2<f32>(ground_marks[mark].along_half.w, ground_marks[mark].across_half.w);
    let spread = (vec2<f32>(f32(x), f32(z)) / f32(quads) * 2.0 - 1.0) * half_size;
    let along = ground_marks[mark].along_half.xyz;
    let across = ground_marks[mark].across_half.xyz;
    let up = ground_marks[mark].up_scorch.xyz;
    let world = ground_marks[mark].centre_seed.xyz + along * spread.x + across * spread.y + up * mark_post(mark, x, z);
    let rise = vec2<f32>(mark_post(mark, x + 1, z) - mark_post(mark, x - 1, z), mark_post(mark, x, z + 1) - mark_post(mark, x, z - 1));
    let slope = rise * f32(quads) / (4.0 * half_size);
    let toward = view.eye - world;
    let away = max(length(toward), 0.001);
    let clip = view.clip_from_world * vec4<f32>(world, 1.0);
    let lifted = view.clip_from_world * vec4<f32>(world + toward / away * min(MARK_LIFT_M, away * 0.5), 1.0);
    var out: GroundVarying;
    out.clip_position = vec4<f32>(clip.xy, select(clip.z, lifted.z / lifted.w * clip.w, lifted.w > 0.0001 && clip.w > 0.0001), clip.w);
    out.spread = spread;
    out.world_normal = normalize(up - along * slope.x - across * slope.y);
    out.world = world;
    out.mark = mark;
    out.shade = matter_shade(ground_marks[mark].centre_seed.xyz);
    return out;
}

@fragment
fn fs_ground(in: GroundVarying) -> @location(0) vec4<f32> {
    let mark = in.mark;
    let seed = ground_marks[mark].centre_seed.w;
    let up = ground_marks[mark].up_scorch.xyz;
    let scorch = ground_marks[mark].up_scorch.w;
    let radius = ground_marks[mark].shades_radius_reach.z;
    let reach = ground_marks[mark].shades_radius_reach.w;
    let distance_ = length(view.eye - in.world);
    let shown = 1.0 - smoothstep(MARK_FADE_M.x, MARK_FADE_M.y, distance_);
    let level = light.sun_direction - up * dot(light.sun_direction, up);
    let sunward = in.spread + vec2<f32>(dot(level, ground_marks[mark].along_half.xyz), dot(level, ground_marks[mark].across_half.xyz)) * radius * 0.5;
    let near = length(vec2<f32>(max(abs(sunward.x) - reach, 0.0), sunward.y));
    let share = clamp(in.spread.x / max(2.0 * reach, 0.01) + 0.5, 0.0, 1.0);
    let contact = mix(ground_marks[mark].shades_radius_reach.x, ground_marks[mark].shades_radius_reach.y, share);
    let dark = contact * 0.55 * (1.0 - smoothstep(radius * 0.35, radius * 1.25 + 0.3, near)) * shown;
    var burnt = 0.0;
    var albedo = vec3<f32>(0.022, 0.019, 0.017);
    if (scorch > 0.0) {
        let size = select(radius + 0.25 + 0.35 * scorch, 0.6 + 0.9 * scorch, reach <= 0.0);
        let run = length(vec2<f32>(max(abs(in.spread.x) - reach, 0.0), in.spread.y)) / size;
        let ragged = matter_noise(vec3<f32>(in.spread * 3.1, seed)) * 0.65 + matter_noise(vec3<f32>(in.spread * 11.0, seed + 5.0)) * 0.35;
        burnt = (1.0 - smoothstep(0.45, 1.0, run + (ragged - 0.5) * 0.7)) * min(scorch * 1.4, 1.0) * 0.9 * shown;
        let flakes = mix(smoothstep(0.55, 0.75, matter_noise(vec3<f32>(in.spread * 23.0, seed + 9.0))), 0.3, smoothstep(6.0, 18.0, distance_));
        albedo = mix(albedo, vec3<f32>(0.24, 0.23, 0.215), flakes * (1.0 - smoothstep(0.0, 0.6, run)) * 0.6);
    }
    let lit = matter_veiled(matter_lit(albedo, normalize(in.world_normal), 0.0, in.shade), in.clip_position);
    return vec4<f32>(lit * burnt * (1.0 - dark), (1.0 - burnt) * (1.0 - dark));
}
