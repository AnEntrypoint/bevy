@group(1) @binding(4) var<storage, read> tree_lean: array<u32>;

fn lean_of(index: u32) -> u32 {
    return tree_lean[arrayLength(&tree_lean) / 2u + index];
}

fn leaned(rotation: vec4<f32>, packed: u32, height_m: f32) -> vec3<f32> {
    return quat_rotate(rotation, air_leaned(air_unpack_lean(packed), height_m));
}
