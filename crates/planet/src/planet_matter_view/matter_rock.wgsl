struct MatterRockVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct MatterRockVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) variant_tint: f32,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) index: u32,
    @location(5) world: vec3<f32>,
    @location(6) @interpolate(flat) shade: f32,
}

@vertex
fn vs_matter_rock(vertex: MatterRockVertex) -> MatterRockVarying {
    let index = vertex.instance_index;
    let chunk_rotation = matter_pieces[index].chunk_rotation;
    let rotation = quat_mul(chunk_rotation, matter_pieces[index].turn);
    let size = matter_pieces[index].local_scale.w;
    let scale = vec3<f32>(size, size * matter_pieces[index].yaw_squash_variant_radius.y, size);
    let base = matter_pieces[index].chunk_origin_phase.xyz + quat_rotate(chunk_rotation, matter_pieces[index].local_scale.xyz);
    let world = matter_posed(index, base + quat_rotate(rotation, vertex.position * scale));
    var out: MatterRockVarying;
    out.clip_position = view.clip_from_world * vec4<f32>(world, 1.0);
    out.world = world;
    out.shade = matter_shade(base);
    out.local_position = vertex.position;
    out.world_normal = matter_turned(index, normalize(quat_rotate(rotation, vertex.normal / scale)));
    out.variant_tint = min(1.0, VARIANT_TINT_BASE + matter_pieces[index].yaw_squash_variant_radius.z * VARIANT_TINT_SPAN);
    out.uv = vertex.uv;
    out.index = index;
    return out;
}

@fragment
fn fs_matter_rock(in: MatterRockVarying) -> @location(0) vec4<f32> {
    let index = in.index;
    let body = matter_body(index, in.local_position);
    let foot = max(length(dpdx(body)), length(dpdy(body)));
    var normal = normalize(in.world_normal);
    var albedo = vec3<f32>(in.variant_tint) * rock_albedo(in.local_position);
    var open = 1.0;
    if (in.uv.x > CUT_UV_LIMIT) {
        let look = matter_stone(index, body, albedo, in.uv.y, foot);
        albedo = look.albedo;
        normal = normalize(normal + matter_relief(body, vec3<f32>(0.0, 1.0, 0.0), false) * look.relief);
        open = clamp(in.uv.x - CUT_UV, 0.1, 1.0);
    }
    if ((matter_pieces[index].tint_species_flags_char.z & MATTER_BURNT) != 0u) {
        let burnt = matter_burnt(index, body);
        albedo = mix(albedo, vec3<f32>(0.03, 0.027, 0.025), burnt.amount * 0.75);
    }
    var lit = matter_lit(albedo, normal, 0.0, in.shade);
    if (in.uv.x > CUT_UV_LIMIT) {
        lit = (lit + matter_sheen(normal, in.world, 0.09, in.shade)) * open;
    }
    return vec4<f32>(matter_veiled(lit, in.clip_position), 1.0);
}
