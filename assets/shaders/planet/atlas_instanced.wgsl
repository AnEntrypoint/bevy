struct View {
    clip_from_world: mat4x4<f32>,
}

const GRID_SIDE: u32 = 12u;
const CORNER_SIDE: u32 = 10u;
const LAST_CELL: u32 = 9u;
const LAST_RING: u32 = 11u;
const TEXELS_PER_CORNER: u32 = 3u;
const NO_LAYER: f32 = -1.0;
const EPOCH_WORDS: u32 = 256u;
const RECORD_WORDS: u32 = 8u;
const VISIBLE_BASE: u32 = 16640u;

@group(0) @binding(0) var<uniform> view: View;
@group(2) @binding(100) var<storage, read> words: array<u32>;
@group(2) @binding(101) var rows: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @location(6) @interpolate(flat) instance_index: u32,
}

struct ShadowOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) unclipped_depth: f32,
}

struct PatchVertex {
    world: vec3<f32>,
    normal: vec3<f32>,
    climate: vec2<f32>,
    height: f32,
}

fn is_ring(grid: u32) -> bool {
    return grid == 0u || grid == LAST_RING;
}

fn corner_of(grid: u32) -> u32 {
    return min(max(grid, 1u) - 1u, LAST_CELL);
}

struct Placement {
    origin: vec3<f32>,
    shift: vec3<f32>,
    layer: u32,
}

fn word_vec3(at: u32) -> vec3<f32> {
    return vec3<f32>(bitcast<f32>(words[at]), bitcast<f32>(words[at + 1u]), bitcast<f32>(words[at + 2u]));
}

fn placement(instance_index: u32) -> Placement {
    let base = EPOCH_WORDS + words[VISIBLE_BASE + instance_index] * RECORD_WORDS;
    let epoch = words[base + 4u];
    return Placement(word_vec3(base), word_vec3(epoch * 4u), words[base + 3u]);
}

fn patch_vertex(vertex_index: u32, instance_index: u32) -> PatchVertex {
    let record = placement(instance_index);
    let gx = vertex_index % GRID_SIDE;
    let gy = vertex_index / GRID_SIDE;
    let corner = corner_of(gy) * CORNER_SIDE + corner_of(gx);
    let column = i32(corner * TEXELS_PER_CORNER);
    let row = i32(record.layer);
    let surface = textureLoad(rows, vec2<i32>(column, row), 0);
    let skirt = textureLoad(rows, vec2<i32>(column + 1, row), 0);
    let facing = textureLoad(rows, vec2<i32>(column + 2, row), 0);
    let local = select(surface.xyz, skirt.xyz, is_ring(gx) || is_ring(gy));
    var out: PatchVertex;
    out.world = (record.origin + record.shift) + local;
    out.normal = facing.xyz;
    if (any(facing.xyz != vec3<f32>(0.0))) {
        out.normal = normalize(facing.xyz);
    }
    out.climate = vec2<f32>(skirt.w, facing.w);
    out.height = surface.w;
    return out;
}

@vertex
fn vertex(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> VertexOutput {
    let point = patch_vertex(vertex_index, instance_index);
    var out: VertexOutput;
    out.world_position = vec4<f32>(point.world, 1.0);
    out.position = view.clip_from_world * out.world_position;
    out.world_normal = point.normal;
    out.uv = point.climate;
    out.uv_b = vec2<f32>(point.height, NO_LAYER);
    out.instance_index = 0u;
    return out;
}

fn shadow_clip(vertex_index: u32, instance_index: u32) -> ShadowOutput {
    let point = patch_vertex(vertex_index, instance_index);
    var out: ShadowOutput;
    out.position = view.clip_from_world * vec4<f32>(point.world, 1.0);
    out.unclipped_depth = out.position.z;
    return out;
}

@vertex
fn shadow_vertex(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> ShadowOutput {
    return shadow_clip(vertex_index, instance_index);
}

@vertex
fn shadow_vertex_clamped(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> ShadowOutput {
    var out = shadow_clip(vertex_index, instance_index);
    out.position.z = min(out.position.z, 1.0);
    return out;
}

@fragment
fn shadow_fragment(input: ShadowOutput) -> @builtin(frag_depth) f32 {
    return input.unclipped_depth;
}
