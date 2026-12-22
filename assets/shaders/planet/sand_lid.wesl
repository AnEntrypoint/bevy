import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};

struct LidWater {
    origin_in_render: vec3<f32>,
    tide: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<storage, read> water: LidWater;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<storage, read> shore: Shore;

struct LidIn {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) dir: vec3<f32>,
}

struct LidOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn lid_vertex(in: LidIn) -> LidOut {
    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);
    let still = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(in.position, 1.0)).xyz;
    var out: LidOut;
    out.world = still + in.dir * water.tide;
    out.clip = position_world_to_clip(out.world);
    return out;
}

@fragment
fn lid_fragment(in: LidOut) -> @location(0) vec4<f32> {
    let q = in.world - shore.centre_in_render;
    let across = length(vec2<f32>(dot(q, shore.east), dot(q, shore.north)));
    if (shore.covers >= 0.5 && across < SHORE_CUT_SHARE * shore.half_m && dot(q, shore.up) > SHORE_FAR_SIDE_M) {
        discard;
    }
    return vec4<f32>(0.0);
}
