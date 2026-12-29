struct MatterShoreVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct MatterShoreVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) mould: vec3<f32>,
    @location(3) mould_normal: vec3<f32>,
    @location(4) world: vec3<f32>,
    @location(5) @interpolate(flat) index: u32,
    @location(6) @interpolate(flat) look: vec4<f32>,
}

const SHORE_CUT_UV: f32 = 48.0;
const SHORE_CUT_LIMIT: f32 = 40.0;
const SHORE_WILT: f32 = 0.09;
const SHORE_HOLE_EDGE: f32 = 0.1;
const SHORE_HOLE_GLOW: vec3<f32> = vec3<f32>(2.6, 0.62, 0.06);

@vertex
fn vs_matter_shore(vertex: MatterShoreVertex) -> MatterShoreVarying {
    let index = vertex.instance_index;
    let chunk_rotation = matter_pieces[index].chunk_rotation;
    let rotation = quat_mul(chunk_rotation, matter_pieces[index].turn);
    let scale = matter_pieces[index].local_scale.w;
    let variant = matter_pieces[index].yaw_squash_variant_radius.z;
    let stiffness = matter_pieces[index].root.w;
    let base = matter_pieces[index].chunk_origin_phase.xyz + quat_rotate(chunk_rotation, matter_pieces[index].local_scale.xyz);
    let up = quat_rotate(chunk_rotation, vec3<f32>(0.0, 1.0, 0.0));
    let own = vertex.position * scale;
    let flutters = shore_flutters(shore_kind(vertex.uv));
    let along = min(fract(vertex.uv.y / SHORE_TONE_STRIDE) * SHORE_TONE_STRIDE, 1.0);
    var lean = vec2<f32>(0.0);
    if (stiffness > 0.0 && air.amount > 0.0) {
        let cycles = vec2<u32>(vec2<f32>(matter_pieces[index].shake.w, matter_pieces[index].bark_seed.w));
        lean = quat_rotate(vec4<f32>(-chunk_rotation.xyz, chunk_rotation.w), air_sway(base, cycles, variant * 6.2831853, stiffness)).xz;
    }
    let phase = view.tree_sway_phase * 4.0 + variant * 6.2831853 + dot(vertex.position, vec3<f32>(5.1, 2.3, 4.4));
    let blown = flutters * min(1.0, length(lean) * 5.0) * along * SHORE_FLUTTER_M;
    let flutter = vec3<f32>(sin(phase), 0.8 * cos(phase * 1.5), sin(phase * 0.5 + 0.7)) * blown;
    var world = base + quat_rotate(rotation, own + flutter) + quat_rotate(chunk_rotation, air_leaned(lean, own.y)) * matter_steady(index, up);
    world = matter_posed(index, matter_shaken(index, world, own.y));
    let flags = matter_pieces[index].tint_species_flags_char.z;
    if (flutters > 0.0 && (flags & MATTER_MOVING) != 0u) {
        world = matter_trailing(index, world, fract(dot(vertex.position, vec3<f32>(1.7, 2.3, 3.1))));
    }
    if (flutters > 0.0 && (flags & MATTER_BURNT) != 0u) {
        world = world - up * (matter_burnt(index, matter_body(index, vertex.position)).amount * along * along * scale * SHORE_WILT);
    }
    let end = matter_pieces[index].char_lo.w;
    let fade = matter_pieces[index].char_reach.w;
    let shown = clamp((end - length(base - view.eye)) / max(fade, 0.001), 0.0, 1.0);
    let height = length(base - air.centre) - air.radius_m;

    var out: MatterShoreVarying;
    out.clip_position = view.clip_from_world * vec4<f32>(world, 1.0);
    out.uv = vertex.uv;
    out.world_normal = matter_turned(index, quat_rotate(rotation, vertex.normal));
    out.mould = vertex.position;
    out.mould_normal = vertex.normal;
    out.world = world;
    out.index = index;
    out.look = vec4<f32>(matter_shade(base), shown, 0.84 + 0.3 * fract(variant * 7.31), 1.0 - smoothstep(SHORE_SPLASH_M.x, SHORE_SPLASH_M.y, height));
    return out;
}

@fragment
fn fs_matter_shore(in: MatterShoreVarying, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let index = in.index;
    let body = matter_body(index, in.mould);
    let foot = max(length(dpdx(body)), length(dpdy(body)));
    let wide = fwidth(in.uv.y);
    if (shore_noise(in.clip_position.xy) >= in.look.y) {
        discard;
    }
    let is_cut = in.uv.x > SHORE_CUT_LIMIT;
    let is_burnt = (matter_pieces[index].tint_species_flags_char.z & MATTER_BURNT) != 0u;
    let kind = shore_kind(in.uv);
    let leafy = !is_cut && shore_flutters(kind) > 0.0;
    var burnt = Burnt(0.0, 0.0, 0.0);
    var smoulder = 0.0;
    if (is_burnt) {
        burnt = matter_burnt(index, body);
        if (leafy) {
            let hole = 0.28 + 0.6 * matter_noise(body * 0.021);
            if (burnt.amount > hole) {
                discard;
            }
            smoulder = smoothstep(hole - SHORE_HOLE_EDGE, hole, burnt.amount) * smoothstep(0.12, 0.5, burnt.heat);
        }
    }
    let facing = normalize(in.world_normal + vec3<f32>(0.0, 0.000001, 0.0));
    var normal = facing * select(-1.0, 1.0, front_facing);
    var albedo = vec3<f32>(0.0);
    var shade = in.look.x;
    var open = 1.0;
    if (is_cut) {
        let grain = matter_pieces[index].grain_rays.xyz;
        let cut = matter_wood(index, body, matter_body_direction(index, in.mould_normal), in.uv.y, foot);
        albedo = cut.albedo;
        normal = normalize(normal + matter_relief(body, grain, true) * cut.relief);
        open = clamp(in.uv.x - SHORE_CUT_UV, 0.72, 1.0);
    } else {
        let tone = floor((in.uv.y + 0.5) / SHORE_TONE_STRIDE);
        let along = max(in.uv.y - tone * SHORE_TONE_STRIDE, 0.0);
        albedo = shore_albedo(kind, in.uv.x - 2.0 * f32(kind), along, in.mould, wide) * (tone / SHORE_TONE_STEPS * in.look.z);
        shade = shade * mix(0.72, 1.0, clamp(along, 0.0, 1.0));
    }
    var scorched = Scorched(albedo, 0.0, vec3<f32>(0.0), 0.0, vec3<f32>(0.0));
    if (is_burnt && burnt.amount > 0.002) {
        scorched = matter_scorched(albedo, body, burnt, foot, view.tree_sway_phase);
        albedo = scorched.albedo;
        normal = normalize(normal + scorched.relief);
    }
    albedo = albedo * mix(1.0, 1.0 - AIR_WET_DARKENING, in.look.w);
    plant_sun = shade;
    plant_through = select(shore_through(kind), 0.0, is_cut) * (1.0 - burnt.amount);
    var lit = light_surface(albedo, normal);
    if (is_cut) {
        lit = (lit + matter_sheen(normal, in.world, 0.05 * (1.0 - burnt.amount), shade)) * open;
    }
    if (scorched.coal > 0.0) {
        lit = lit + matter_sheen(normal, in.world, scorched.sheen, shade) + scorched.glow;
    }
    lit = lit + SHORE_HOLE_GLOW * smoulder;
    return vec4<f32>(matter_veiled(lit, in.clip_position), 1.0 + scorched.coal);
}
