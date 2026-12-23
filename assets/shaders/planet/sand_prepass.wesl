import bevy_pbr::{
    prepass::io::VertexOutput,
    render::{
        mesh_functions,
        view_transformations::position_world_to_clip,
    },
};

@vertex
fn vertex(in: SandVertex) -> VertexOutput {
    let point = sand_point(in);
    var out: VertexOutput;
    out.world_position = vec4<f32>(point.world, 1.0);
    out.position = position_world_to_clip(point.world);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = in.climate;
@if(VERTEX_UVS_B)
    out.uv_b = vec2<f32>(point.height, point.delta);
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = normalize(point.facing);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = out.world_position;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
    return out;
}
