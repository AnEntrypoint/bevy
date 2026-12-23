struct LivingRockVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_position: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) variant_tint: f32,
    @location(3) @interpolate(flat) shade: f32,
}

@vertex
fn vs_rock(vertex: RockVertex) -> LivingRockVarying {
    let plain = plain_vs_rock(vertex);
    return LivingRockVarying(
        plain.clip_position,
        plain.local_position,
        plain.world_normal,
        plain.variant_tint,
        air_unpack_shade(lean_of(visible_index(vertex.instance_index))),
    );
}

@fragment
fn fs_rock(in: LivingRockVarying) -> @location(0) vec4<f32> {
    plant_sun = in.shade;
    let plain = RockVarying(in.clip_position, in.local_position, in.world_normal, in.variant_tint);
    return vec4<f32>(plant_veiled(light_surface(rock_surface(plain), normalize(in.world_normal)), in.clip_position), 1.0);
}
