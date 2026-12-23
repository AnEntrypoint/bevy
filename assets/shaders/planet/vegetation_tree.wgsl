struct TreeVertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct TreeVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec3<f32>,
    @location(3) @interpolate(flat) species: u32,
#ifdef VEG_LIVING
    @location(4) @interpolate(flat) shade: f32,
#endif
}

struct ProbeVarying {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) probe: vec3<f32>,
}

struct PlacedVertex {
    tree: TreeInstance,
    rotation: vec4<f32>,
    clip_position: vec4<f32>,
}

fn yaw_quat(yaw: f32) -> vec4<f32> {
    return vec4<f32>(0.0, sin(yaw * 0.5), 0.0, cos(yaw * 0.5));
}

#ifdef VEG_LIVING
const LEAF_FLUTTER_M: f32 = 0.014;
const BARK_WIDENED_PIXELS: f32 = 0.35;

var<private> placed_shade: f32 = 1.0;

fn leaf_flutter(vertex: TreeVertex, wind_phase: f32) -> vec3<f32> {
    let leaf = step(-0.5, vertex.uv.x);
    let phase = view.tree_sway_phase * 5.0 + wind_phase + dot(vertex.position, vec3<f32>(2.7, 1.9, 3.1));
    return vec3<f32>(sin(phase), 0.6 * cos(phase * 1.4), sin(phase * 0.8 + 1.1)) * (leaf * LEAF_FLUTTER_M * view.wind_strength * air.amount);
}

fn bark_widened(vertex: TreeVertex, base: vec3<f32>) -> vec3<f32> {
    let bark = select(0.0, 1.0, vertex.uv.x < BARK_UV_THRESHOLD);
    return vertex.normal * (bark * BARK_WIDENED_PIXELS * view.pixel_slope * distance(view.eye, base) * air.amount);
}
#endif

fn place(vertex: TreeVertex) -> PlacedVertex {
#ifdef VEG_LIVING
    let index = visible_index(vertex.instance_index);
    let tree = trees[index];
    let packed = lean_of(index);
    placed_shade = air_unpack_shade(packed);
#else
    let tree = trees[visible_index(vertex.instance_index)];
#endif
    let chunk = chunk_of(tree.chunk);
    let rotation = quat_mul(quat_mul(chunk.rotation, tree.tilt), yaw_quat(tree.yaw));
    let world = chunk.origin
        + quat_rotate(chunk.rotation, tree.local_position)
#ifdef VEG_LIVING
        + quat_rotate(rotation, (vertex.position + leaf_flutter(vertex, tree.wind_phase)) * tree.scale + bark_widened(vertex, chunk.origin + quat_rotate(chunk.rotation, tree.local_position)))
        + leaned(chunk.rotation, packed, vertex.position.y * tree.scale);
#else
        + quat_rotate(rotation, wind_displacement(vertex.position, tree.wind_phase) * tree.scale);
#endif
    return PlacedVertex(tree, rotation, view.clip_from_world * vec4<f32>(world, 1.0));
}

@vertex
fn vs_tree(vertex: TreeVertex) -> TreeVarying {
    let placed = place(vertex);
    var out: TreeVarying;
    out.clip_position = select(placed.clip_position, placed.clip_position * 0.0, materials.look.z > 2.5);
    out.world_normal = quat_rotate(placed.rotation, vertex.normal);
    out.uv = vertex.uv;
    out.tint = select(vec3<f32>(1.0), unpack_tint(placed.tree.tint_rgb8), materials.look.y > 0.5);
    out.species = placed.tree.species_and_shape & 255u;
#ifdef VEG_LIVING
    out.shade = placed_shade;
#endif
    return out;
}

@fragment
fn fs_tree(in: TreeVarying, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    if (materials.look.z > 1.5) {
        discard;
    }
    let surface = sample_surface(in.uv, in.species);
    if (surface.texel.a < surface.alpha_cutoff) {
        discard;
    }
    let normal = normalize(in.world_normal) * select(-1.0, 1.0, front_facing);
    let tint = select(in.tint, vec3<f32>(dot(in.tint, LUMA)), surface.is_bark);
#ifdef VEG_LIVING
    plant_sun = in.shade;
    plant_through = select(0.5 * air.amount, 0.0, surface.is_bark);
    return vec4<f32>(plant_veiled(light_surface(surface.texel.rgb * tint, normal), in.clip_position), 1.0);
#else
    return vec4<f32>(light_surface(surface.texel.rgb * tint, normal), 1.0);
#endif
}

@vertex
fn vs_tree_probe(vertex: TreeVertex) -> ProbeVarying {
    let placed = place(vertex);
    let displaced = wind_displacement(vertex.position, placed.tree.wind_phase);
    var out: ProbeVarying;
    out.clip_position = placed.clip_position;
    out.probe = vec3<f32>(displaced.x - vertex.position.x, displaced.z - vertex.position.z, vertex.position.y);
    return out;
}

@fragment
fn fs_tree_probe(in: ProbeVarying) -> @location(0) vec4<f32> {
    return vec4<f32>(in.probe, 1.0);
}
