@group(1) @binding(3) var<storage, read> rock_lean: array<u32>;

fn lean_of(index: u32) -> u32 {
    return rock_lean[arrayLength(&rock_lean) / 2u + index];
}
