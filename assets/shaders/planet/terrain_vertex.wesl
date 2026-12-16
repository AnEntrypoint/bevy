import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput},
    mesh_bindings::mesh,
    mesh_functions,
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(108) var heights: texture_2d<f32>;

const GRID_SIDE: u32 = 12u;
const CORNER_SIDE: u32 = 10u;
const LAST_CELL: u32 = 9u;

fn corner_texel(vertex_index: u32) -> u32 {
    let x = vertex_index % GRID_SIDE;
    let y = vertex_index / GRID_SIDE;
    let cx = min(max(x, 1u) - 1u, LAST_CELL);
    let cy = min(max(y, 1u) - 1u, LAST_CELL);
    return cy * CORNER_SIDE + cx;
}

@vertex
fn vertex(vertex_in: Vertex, @builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    var local_position = vertex_in.position;
    let layer = vertex_in.uv_b.y;
    if (layer >= 0.0) {
        let mesh_vertex = vertex_index - mesh[vertex_in.instance_index].first_vertex_index;
        let atlas_height = textureLoad(heights, vec2<i32>(i32(corner_texel(mesh_vertex)), i32(layer)), 0).r;
        local_position = local_position + vertex_in.normal * (atlas_height - vertex_in.uv_b.x);
    }
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(local_position, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex_in.normal, vertex_in.instance_index);
    out.uv = vertex_in.uv;
    out.uv_b = vertex_in.uv_b;
    return out;
}
