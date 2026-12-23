import bevy_pbr::render::{
    forward_io::VertexOutput,
    mesh_functions,
    view_transformations::position_world_to_clip,
};

@vertex
fn vertex(in: SandVertex) -> VertexOutput {
    let point = sand_point(in);
    var out: VertexOutput;
    out.world_position = vec4<f32>(point.world, 1.0);
    out.position = position_world_to_clip(point.world);
    out.world_normal = point.facing;
    out.uv = in.climate;
    out.uv_b = vec2<f32>(point.height, point.delta);
    out.color = vec4<f32>(point.base, in.after_and_fresh.y);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = in.instance_index;
    return out;
}
