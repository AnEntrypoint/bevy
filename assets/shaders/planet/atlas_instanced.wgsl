struct View {
    view_proj: mat4x4<f32>,
}

struct Record {
    origin: vec3<f32>,
    layer: u32,
    face: u32,
    level: u32,
    x: u32,
    y: u32,
}

const CORNER_SIDE: i32 = 10;
const LAST_CELL: i32 = 9;

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> records: array<Record>;
@group(0) @binding(2) var heights: texture_2d<f32>;

struct VertexIn {
    @builtin(instance_index) instance: u32,
    @location(0) grid: vec2<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) height: f32,
}

@vertex
fn vertex(input: VertexIn) -> VertexOut {
    let record = records[input.instance];
    let x = clamp(i32(input.grid.x) - 1, 0, LAST_CELL);
    let y = clamp(i32(input.grid.y) - 1, 0, LAST_CELL);
    let texel = y * CORNER_SIDE + x;
    let height = textureLoad(heights, vec2<i32>(texel, i32(record.layer)), 0).r;
    let local = record.origin + vec3<f32>(input.grid.x, input.grid.y, height);
    var out: VertexOut;
    out.clip = view.view_proj * vec4<f32>(local, 1.0);
    out.height = height;
    return out;
}

@fragment
fn fragment(input: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(fract(input.height), 0.5, 0.5, 1.0);
}
