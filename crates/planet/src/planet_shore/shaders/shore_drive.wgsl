@group(0) @binding(41) var<storage, read> shore: Shore;
@group(0) @binding(42) var<storage, read_write> drive: array<f32>;

const DRIVE_SIDE: u32 = 81u;
const PACE_ASK_S: f32 = 0.05;
const LIP_RIDES_ON_S: f32 = 0.8;
const LIP_LEFT_FOAM: f32 = 0.9;

fn lip_pace(surf: ShoreSurf) -> f32 {
  let breaker = max(surf.breaker, 0.01);
  return (surf_ride(surf.coast.slope, surf.due, breaker) - surf_ride(surf.coast.slope, surf.due + PACE_ASK_S, breaker)) / PACE_ASK_S;
}

fn lip_hold(surf: ShoreSurf) -> f32 {
  if (surf.breaker <= 0.0) {
    return 0.0;
  }
  let since = surf_arrival(surf.breaker / SURF_BREAK_SHARE, surf.coast.slope) - surf.due;
  let hang = surf_hang(surf.breaker);
  let while_thrown = smoothstep(-SURF_RISE_S, 0.2 * hang, since) * (1.0 - smoothstep(hang, hang + LIP_RIDES_ON_S, since));
  let on_top = smoothstep(0.1, 0.7, surf_bell(surf.behind / (1.2 * max(surf.form.wide, 0.1))));
  return while_thrown * on_top * smoothstep(0.2, 0.55, surf.form.height) * surf.share;
}

fn lip_foam(surf: ShoreSurf) -> f32 {
  return LIP_LEFT_FOAM * surf.form.foam * surf.share * smoothstep(SURF_CALM_FROM_M, SURF_CALM_FULL_M, surf.coast.depth);
}

fn drive_place(point: vec2<u32>) -> vec2<f32> {
  return (vec2<f32>(point) / f32(DRIVE_SIDE - 1u) * 2.0 - 1.0) * shore.half_m;
}

fn sea_level(across: vec2<f32>, surf: ShoreSurf) -> f32 {
  let lift = shore.tide - dot(across, across) / (2.0 * shore.radius);
  let rel = shore.centre_in_render + shore.east * across.x + shore.north * across.y + shore.up * lift - water.camera_in_render;
  let charts = sea_charts(water.cam_dir * (1.0 + water.cam_alt / water.planet_radius) + rel / water.planet_radius, water.planet_radius);
  return shore.tide + wave_height(charts, rel) * (1.0 - surf.near) + surf.rise;
}

@compute @workgroup_size(8, 8)
fn drive_edges(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x < DRIVE_SIDE && id.y < DRIVE_SIDE) {
    let across = drive_place(id.xy);
    let surf = shore_surf(across, 0.0);
    drive[id.y * DRIVE_SIDE + id.x] = sea_level(across, surf);
    let lip = vec4<f32>(surf.coast.toward * lip_pace(surf), lip_hold(surf), lip_foam(surf));
    let base = 2u * DRIVE_SIDE * DRIVE_SIDE + (id.y * DRIVE_SIDE + id.x) * 4u;
    drive[base] = lip.x;
    drive[base + 1u] = lip.y;
    drive[base + 2u] = lip.z;
    drive[base + 3u] = lip.w;
  }
}

@compute @workgroup_size(8, 8)
fn drive_before(@builtin(global_invocation_id) id: vec3<u32>) {
  if (id.x < DRIVE_SIDE && id.y < DRIVE_SIDE) {
    drive[(DRIVE_SIDE + id.y) * DRIVE_SIDE + id.x] = sea_level(drive_place(id.xy), shore_surf(drive_place(id.xy), shore.surf_passed));
  }
}
