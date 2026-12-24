@group(0) @binding(41) var<storage, read> shore: Shore;
@group(0) @binding(42) var<storage, read_write> drive: array<f32>;

const DRIVE_SIDE: u32 = 81u;

fn sea_level(point: vec2<u32>, passed: f32) -> f32 {
  let across = (vec2<f32>(point) / f32(DRIVE_SIDE - 1u) * 2.0 - 1.0) * shore.half_m;
  let lift = shore.tide - dot(across, across) / (2.0 * shore.radius);
  let rel = shore.centre_in_render + shore.east * across.x + shore.north * across.y + shore.up * lift - water.camera_in_render;
  let charts = sea_charts(water.cam_dir * (1.0 + water.cam_alt / water.planet_radius) + rel / water.planet_radius, water.planet_radius);
  let surf = shore_surf(across, passed);
  return shore.tide + wave_height(charts, rel) * (1.0 - surf.near) + surf.rise;
}

@compute @workgroup_size(8, 8)
fn drive_edges(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x < DRIVE_SIDE && id.y < DRIVE_SIDE) {
    drive[id.y * DRIVE_SIDE + id.x] = sea_level(id.xy, 0.0);
  }
}

@compute @workgroup_size(8, 8)
fn drive_before(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x < DRIVE_SIDE && id.y < DRIVE_SIDE) {
    drive[(DRIVE_SIDE + id.y) * DRIVE_SIDE + id.x] = sea_level(id.xy, shore.surf_passed);
  }
}
