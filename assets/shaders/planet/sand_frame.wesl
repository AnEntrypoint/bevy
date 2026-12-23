
struct SandFrame {
    planet_center: vec3<f32>,
    skip: u32,
    tex_cam_frac: vec3<f32>,
    morph_clock: f32,
    sun_dir: vec3<f32>,
    share: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<storage, read> sand: SandFrame;
