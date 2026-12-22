
const MORPH_SECONDS: f32 = 0.5;

struct SandVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) climate: vec2<f32>,
    @location(3) height_and_before: vec2<f32>,
    @location(8) coarse: vec4<f32>,
    @location(9) facing_before: vec3<f32>,
    @location(10) facing_after: vec3<f32>,
    @location(11) after_and_fresh: vec2<f32>,
}

struct SandPoint {
    world: vec3<f32>,
    base: vec3<f32>,
    facing: vec3<f32>,
    height: f32,
    delta: f32,
}

fn sand_point(in: SandVertex) -> SandPoint {
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    var out: SandPoint;
    out.world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(in.position, 1.0)).xyz;
    out.base = in.normal;
    out.height = in.height_and_before.x;
    out.delta = mix(in.height_and_before.y, in.after_and_fresh.x, sand.share);
    var rise = out.delta;
    let morph_start = bitcast<f32>(mesh_functions::get_tag(in.instance_index));
    let coarse_share = 1.0 - smoothstep(0.0, MORPH_SECONDS, sand.morph_clock - morph_start);
    if (coarse_share > 0.0 && morph_start > 0.0) {
        rise += in.coarse.w * coarse_share;
        out.height += in.coarse.w * coarse_share;
        out.base = normalize(mix(in.normal, in.coarse.xyz, coarse_share));
    }
    if (rise != 0.0) {
        out.world += normalize(out.world - sand.planet_center) * rise;
    }
    out.facing = out.base + (mix(in.facing_before, in.facing_after, sand.share) - in.normal);
    return out;
}
