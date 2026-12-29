struct MatterTreeVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct MatterTreeVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) @interpolate(flat) index: u32,
    @location(4) mould: vec3<f32>,
    @location(5) mould_normal: vec3<f32>,
    @location(6) world: vec3<f32>,
    @location(7) @interpolate(flat) shade: f32,
}

const MATTER_FLUTTER_M: f32 = 0.014;

fn matter_yaw(yaw: f32) -> vec4<f32> {
    return vec4<f32>(0.0, sin(yaw * 0.5), 0.0, cos(yaw * 0.5));
}

@vertex
fn vs_matter_tree(vertex: MatterTreeVertex) -> MatterTreeVarying {
    let index = vertex.instance_index;
    let chunk_rotation = matter_pieces[index].chunk_rotation;
    let scale = matter_pieces[index].local_scale.w;
    let rotation = quat_mul(quat_mul(chunk_rotation, matter_pieces[index].turn), matter_yaw(matter_pieces[index].yaw_squash_variant_radius.x));
    let phase = matter_pieces[index].chunk_origin_phase.w;
    let base = matter_pieces[index].chunk_origin_phase.xyz + quat_rotate(chunk_rotation, matter_pieces[index].local_scale.xyz);
    let steady = matter_steady(index, quat_rotate(chunk_rotation, vec3<f32>(0.0, 1.0, 0.0)));
#ifdef VEG_LIVING
    let leaf = step(BARK_UV_THRESHOLD, vertex.uv.x) * step(vertex.uv.x, CUT_UV_LIMIT);
    let quiver = view.tree_sway_phase * 5.0 + phase + dot(vertex.position, vec3<f32>(2.7, 1.9, 3.1));
    let flutter = vec3<f32>(sin(quiver), 0.6 * cos(quiver * 1.4), sin(quiver * 0.8 + 1.1)) * (leaf * MATTER_FLUTTER_M * view.wind_strength * air.amount);
    let cycles = vec2<u32>(vec2<f32>(matter_pieces[index].shake.w, matter_pieces[index].bark_seed.w));
    var lean: vec2<f32>;
    if (air.amount > 0.0) {
        lean = quat_rotate(vec4<f32>(-chunk_rotation.xyz, chunk_rotation.w), air_sway(base, cycles, phase, matter_pieces[index].root.w)).xz;
    } else {
        let yaw = matter_pieces[index].yaw_squash_variant_radius.x;
        let own = vec2<f32>(sin(phase), 0.6 * cos(phase * 0.8)) * 0.06;
        lean = vec2<f32>(cos(yaw) * own.x + sin(yaw) * own.y, cos(yaw) * own.y - sin(yaw) * own.x);
    }
    let still = base
        + quat_rotate(rotation, (vertex.position + flutter) * scale)
        + quat_rotate(chunk_rotation, air_leaned(lean, vertex.position.y * scale)) * steady;
#else
    let still = base + quat_rotate(rotation, mix(vertex.position, wind_displacement(vertex.position, phase), steady) * scale);
#endif
    var world = matter_shaken(index, still, vertex.position.y * scale);
    world = matter_posed(index, world);
    let leafy = vertex.uv.x > BARK_UV_THRESHOLD && vertex.uv.x < CUT_UV_LIMIT;
    if (leafy && (matter_pieces[index].tint_species_flags_char.z & MATTER_MOVING) != 0u) {
        world = matter_trailing(index, world, fract(dot(vertex.position, vec3<f32>(1.7, 2.3, 3.1))));
    }
    var out: MatterTreeVarying;
    out.clip_position = view.clip_from_world * vec4<f32>(world, 1.0);
    out.world_normal = matter_turned(index, quat_rotate(rotation, vertex.normal));
    out.uv = vertex.uv;
    out.tint = select(vec3<f32>(1.0), unpack_tint(matter_pieces[index].tint_species_flags_char.x), materials.look.y > 0.5);
    out.index = index;
    out.mould = vertex.position;
    out.mould_normal = vertex.normal;
    out.world = world;
    out.shade = matter_shade(base);
    return out;
}

@fragment
fn fs_matter_tree(in: MatterTreeVarying, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let index = in.index;
    let surface = sample_surface(in.uv, matter_pieces[index].tint_species_flags_char.y & 255u);
    let body = matter_body(index, in.mould);
    let foot = max(length(dpdx(body)), length(dpdy(body)));
    let is_cut = in.uv.x > CUT_UV_LIMIT;
    if (!is_cut && surface.texel.a < surface.alpha_cutoff) {
        discard;
    }
    let is_burnt = (matter_pieces[index].tint_species_flags_char.z & MATTER_BURNT) != 0u;
    var burnt = Burnt(0.0, 0.0, 0.0);
    if (is_burnt) {
        burnt = matter_burnt(index, body);
        if (!is_cut && !surface.is_bark && burnt.amount > 0.28 + 0.6 * matter_noise(body * 0.021)) {
            discard;
        }
    }
    var normal = normalize(in.world_normal) * select(-1.0, 1.0, front_facing);
    let tint = select(in.tint, vec3<f32>(dot(in.tint, LUMA)), surface.is_bark);
    var albedo = surface.texel.rgb * tint;
    var open = 1.0;
    if (is_cut) {
        let grain = matter_pieces[index].grain_rays.xyz;
        let look = matter_wood(index, body, matter_body_direction(index, in.mould_normal), in.uv.y, foot);
        albedo = look.albedo;
        normal = normalize(normal + matter_relief(body, grain, true) * look.relief);
        open = clamp(in.uv.x - CUT_UV, 0.72, 1.0);
    }
    var scorched = Scorched(albedo, 0.0, vec3<f32>(0.0), 0.0, vec3<f32>(0.0));
    if (is_burnt && burnt.amount > 0.002) {
        scorched = matter_scorched(albedo, body, burnt, foot, view.tree_sway_phase);
        albedo = scorched.albedo;
        normal = normalize(normal + scorched.relief);
    }
    var lit = matter_lit(albedo, normal, select(0.5, 0.0, surface.is_bark || is_cut), in.shade);
    if (is_cut) {
        lit = (lit + matter_sheen(normal, in.world, 0.05 * (1.0 - burnt.amount), in.shade)) * open;
    }
    if (scorched.coal > 0.0) {
        lit += matter_sheen(normal, in.world, scorched.sheen, in.shade) + scorched.glow;
    }
    return vec4<f32>(matter_veiled(lit, in.clip_position), 1.0 + scorched.coal);
}
